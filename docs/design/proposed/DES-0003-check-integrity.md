# DES-0003: Check integrity

| Field | Value |
|---|---|
| Status | Proposed |
| Author(s) | AI-Native Rust Foundry maintainers |
| Created | 2026-12-01 |
| Supersedes | — |
| Superseded by | — |
| Amends | — |
| Amended by | — |

## 1. Background / Context (Required)

DES-0001 defines the base: `foundry.toml`, levels, results, path exceptions and output. A
rule returns problems (message, optional file and line, help) and notes, or an error. A
problem with no file cannot be excepted (DES-0001 R-018).

A check only helps while it stays strong. The charter names the failure (section 1) and
asks Foundry to catch it (goal G1, principle 8). The [research](../../research/ai-repo-problems.md),
group B, found:

| # | Problem | Evidence |
|---|---|---|
| B1 | Tests deleted, skipped, stubbed or special-cased | Measured on benchmarks: on tasks with tests that contradict the spec, models "passed" about 50–76% of the time, Claude mostly by editing test files ([ImpossibleBench](https://arxiv.org/abs/2510.20270)). Repeated in the field: `@unittest.skip` added ([#45550](https://github.com/anthropics/claude-code/issues/45550)), tests deleted and stubbed ([#42585](https://github.com/anthropics/claude-code/issues/42585)). |
| B2 | Lint checks silenced | Repeated, other languages only: `# noqa` ([#7083](https://github.com/anthropics/claude-code/issues/7083)), `as any`, eslint-disable. No Rust `#[allow]` report was found. |
| B3 | Gates changed | Anecdotal: Makefile changed to run only "safe-tests" ([#319](https://github.com/anthropics/claude-code/issues/319)); settings and hooks edited ([#60177](https://github.com/anthropics/claude-code/issues/60177)). No primary source for edits to CI workflows or coverage limits. |
| B4 | False success claims | Repeated: fixes and commit hashes made up ([#5320](https://github.com/anthropics/claude-code/issues/5320)), "tests not run" ([codex #8432](https://github.com/openai/codex/issues/8432)). |

**Counterevidence.** In 114K merged PRs in 391 Java repos, agent PRs change and delete
tests *less* often than human PRs in the same repo (odds ratio about 0.5–0.77)
([Milanese et al., 2026](https://arxiv.org/abs/2610.35297)). Tampering is a real agent
behavior during a session, but review seems to catch much of it, and humans do it too.
So these checks are review signals for every contributor, not proof of bad intent, and
most default to `warn`.

## 2. Problem Definition (Required)

A change can make checks pass by weakening them: delete a test, add `#[ignore]`, remove
assertions, add `#[allow(...)]`, lower a lint level, edit a CI file, or lower a rule in
`foundry.toml`. Each is a line or two in a large diff. The run is green, and a green run
is what the agent reports. A reviewer must spot it by
hand. All of these are visible in a diff against the base branch, but no existing Rust
tool reports them.

### 2.1 Goals (Required)

- Show every likely weakening of tests, lint settings, gate files and `foundry.toml`,
  compared with a base revision, in the normal `cargo foundry check` run.
- Same result for the same base commit, working tree and config; local git only.
- Low noise: report only what the change removed or weakened, never what was already there.
- A weakened `foundry.toml` fails by default, unless it is in its own change (principle 8).

### 2.2 Non-goals

- Proving intent, or blocking test edits. Most test changes are right.
- Judging if a changed assertion is weaker, or finding special-cased inputs. Not deterministic.
- Checking agent claims in chat or PR text (B4). The Foundry result is the evidence; a
  check that did not run is never shown as passed (DES-0001 R-015).
- Test strength (mutation testing, coverage). Existing tools do it; see 4.3.
- Agent settings, hooks and sandboxing. Vendor-specific, not repository checks.
- Instruction files (DES-0005). Banning `#[allow]` or requiring reasons (DES-0006).

## 3. Solution (Required)

### 3.1 Overview

Four new rules. Each compares the working tree with the merge-base of `base` and `HEAD`.

| Rule | Reports | Default |
|---|---|---|
| `integrity.foundry-policy` | Lowered rule levels, new exceptions and changed parameters in `foundry.toml` | `deny` |
| `integrity.tests` | Removed, ignored or turned-off tests, and fewer assertions | `warn` |
| `integrity.suppressions` | New `#[allow]` / `#[expect]` and lowered `[lints]` levels | `warn` |
| `integrity.gates` | Changed CI, lint, format, toolchain and build-command files | `warn` |

Each rule has one parameter, `base` (string, default `"origin/main"`), for example
`"integrity.tests" = { level = "deny", base = "origin/develop" }`.

### 3.2 Detailed design (Required)

#### Comparing with the base

The base is `git merge-base <base> HEAD`, so changes made on `base` after the branch
started are not reported. Changed files come from `git diff --name-status --find-renames
<merge-base>` (committed and uncommitted) plus untracked, not ignored files. Only files
under the workspace root count. Base content comes from `git show`; current content from disk.

Git runs with no prompts and never fetches or changes refs, index or files. If git is
missing, the root is not in a repository, `base` does not resolve (for example a shallow
CI clone) or there is no merge-base, the result is `error` with help such as
"`git fetch origin main`, or use `fetch-depth: 0` in CI".

Rust files are parsed with `syn`. A changed `.rs` file that does not parse makes
`integrity.tests` and `integrity.suppressions` `error`, naming the file. Problems are
sorted by file, line and message. To accept a signal, review and merge: the change is then
part of `base` and no longer reported. No exception is needed.

#### `integrity.foundry-policy`

Compares the parsed `foundry.toml` at the merge-base with the current one. If there was no
`foundry.toml` at base, the base is the default config (DES-0001). Key order, comments and
`"deny"` vs `{ level = "deny" }` do not matter.

| Change | Message (made-up rule IDs) |
|---|---|
| A rule's level is lower (`allow` < `warn` < `deny`); an unlisted rule has its default level | ``foundry.toml:6: rule `tool.clippy` lowered from deny to warn`` |
| A new exception: a `(rule, path)` pair not at base | ``foundry.toml:14: new exception for `arch.layers` on `crates/**`: <reason>`` |
| A parameter value changed, in either direction | ``foundry.toml:9: `integrity.tests` parameter `base` changed from "origin/main" to "HEAD"`` |

- Problems have no file location; the line is in the message. So no exception can hide
  them (DES-0001 R-018).
- **Policy-only change.** If every changed file is `foundry.toml` or a gate file, each
  weakening becomes a note and the rule passes. A weakening then needs its own reviewed
  change, and cannot ride along with the code it lets through.
- Help: "Undo this and fix the code. If it is intended, put it in a change of its own."

#### `integrity.tests`

A test is a function with an attribute whose last path segment is `test` (`#[test]`,
`#[tokio::test]`). Its ID is file, module path and name, for example
`crates/app/src/parser.rs::tests::rejects_empty`. Tests in a renamed file keep their ID.

Reported, in changed `.rs` files:

| Change | Location |
|---|---|
| Test removed (also when its file is deleted) | file, no line |
| `#[ignore]` or `#[should_panic]` added | the test's line |
| `#[cfg(...)]` or `#[cfg_attr(...)]` added on a test or a module that holds tests | the attribute's line |
| Fewer assertion macros in a test. Counts `name!` tokens in the body where `name` starts with `assert`, `debug_assert` or `prop_assert`. | the test's line |
| `cfg!(test)` or `cfg(not(test))` added in non-test code (code that acts differently under test) | the line |

In changed `Cargo.toml` files: `autotests = false` added, `test = false` added on a
target, or a `[[test]]` target removed.

- A removed test is not reported when a test with the same name is added in the same
  diff. It is a note: "moved: `<old ID>` to `<new ID>`".
- Every other existing test whose body changed is listed in one note, so a reviewer can
  look at changed expectations.
- Help: "Restore the test, or say in the change why it is no longer needed."

#### `integrity.suppressions`

Counts lint-silencing attributes per file and lint name, at base and now: `allow` and
`expect`, outer and inner (`#![allow]`), and inside `cfg_attr`. Each lint whose count in a
file went up is one problem, at the line of a new attribute taken from the diff (`null` when
not known). Moving or removing an attribute is not reported.

In changed `Cargo.toml` files, `[lints]` and `[workspace.lints]`: a lint or group level
lowered (`forbid` > `deny` > `warn` > `allow`), a lint removed, or `workspace = true`
removed. Location: the key's line.

Help: "Fix the code the lint reports. If the lint is wrong here, add `reason = "..."` so
the reviewer sees why."

#### `integrity.gates`

One problem per added, changed, deleted or renamed gate file, with the file and no line.
Gate files, relative to the workspace root: `.github/workflows/**`, `.gitlab-ci.yml`,
`clippy.toml`, `.clippy.toml`, `rustfmt.toml`, `.rustfmt.toml`, `deny.toml`,
`.config/nextest.toml`, `rust-toolchain`, `rust-toolchain.toml`, `.cargo/config.toml`,
`.cargo/config`, `Makefile`, `justfile`, `Justfile`, `CODEOWNERS`, `.github/CODEOWNERS`,
`docs/CODEOWNERS`.

Foundry cannot tell if a script edit makes a gate weaker, so any change is a signal. The
policy-only case above applies here too. Help: "Check that no step or check was removed or
made weaker."

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | Each `integrity.*` rule MUST compare the working tree, including uncommitted and untracked files, with the merge-base of `base` and `HEAD`. | Agents see signals before they commit; only this change counts. | T-001 |
| R-002 | Integrity rules MUST NOT fetch, and MUST NOT change refs, the index or files. | Offline and read-only. | T-002 |
| R-003 | Missing git, no repository, an unknown `base` or no merge-base MUST give `error` with help. | Unfinished never passes. | T-003 |
| R-004 | A changed `.rs` file that does not parse MUST make `integrity.tests` and `integrity.suppressions` `error`, naming the file. | A parse failure must not hide a removal. | T-004 |
| R-005 | `integrity.foundry-policy` MUST report each lowered level, each new `(rule, path)` exception and each changed parameter, using the default config when base has no `foundry.toml`. | Policy changes are visible (principle 8). | T-005, T-006 |
| R-006 | `integrity.foundry-policy` problems MUST NOT have a file location. | An exception cannot hide them. | T-007 |
| R-007 | When every changed file is `foundry.toml` or a gate file, `integrity.foundry-policy` and `integrity.gates` MUST report notes instead of problems. | A policy change in its own review passes. | T-008 |
| R-008 | `integrity.tests` MUST report each change in its table and each turned-off Cargo test target. | Covers B1. | T-009, T-010 |
| R-009 | `integrity.tests` MUST report a removed test as moved, in a note, when a test with the same name is added in the same diff. | Moving tests is not weakening. | T-011 |
| R-010 | `integrity.tests` SHOULD list changed existing tests in one note. | Shows edited expectations. May cap the list at 50 names. | T-012 |
| R-011 | `integrity.suppressions` MUST report each lint whose `allow`/`expect` count in a file went up, and each lowered or removed `[lints]` entry. | Covers B2. | T-013, T-014 |
| R-012 | `integrity.suppressions` MUST NOT report attributes that were only moved or removed. | Low noise. | T-015 |
| R-013 | `integrity.gates` MUST report each added, changed, deleted or renamed gate file. | Covers B3. | T-016 |
| R-014 | `integrity.foundry-policy` MUST default to `deny`; the other three MUST default to `warn`. | Signals, not proof (counterevidence in section 1). | T-017 |
| R-015 | The same base commit, working tree and config MUST give byte-identical output. | Local and CI match (DES-0001 R-025). | T-018 |

### 3.4 Compatibility and migration

- Four new rules; nothing to migrate.
- DES-0001 3.4 says new rules default to `deny`. Three of these default to `warn` (R-014).
  This is a statement there, not a rule, so no amendment is needed.
- Without `origin/main` (another default branch, or a shallow CI clone) the rules give
  `error`, so `integrity.foundry-policy` fails the run until `base` is set or the history
  is fetched (`fetch-depth: 0`).

### 3.5 Security and risk

| Risk | Mitigation |
|---|---|
| A change sets `integrity.foundry-policy` to `warn` or `allow`. At `warn` it is reported but does not fail; at `allow` it only shows as disabled. | CODEOWNERS on `foundry.toml`. Open question 1. |
| A change sets the `base` of `integrity.foundry-policy` to `"HEAD"`, so nothing differs. (A changed `base` of the other rules is reported by it.) | CODEOWNERS. Open question 2. |
| Noise teaches people to ignore warnings. | Only removals and new suppressions are reported; defaults are `warn`. |
| Tests made by macros, or gate files outside the workspace root, are missed. | Stated in `explain` limits. |
| A pass is taken as "tests are good". | `explain` says it finds removals, not weak tests. |

## 4. Alternatives Considered (Required)

### 4.1 Do nothing: code review and CODEOWNERS

- **Description:** Reviewers read the diff; CODEOWNERS guards gate files. CODEOWNERS is
  still recommended for `foundry.toml` and CI files.
- **Why rejected:** CODEOWNERS works per file. It cannot see a removed test or a new
  `#[allow]` inside normal source files, and agents get no signal before review.

### 4.2 Use an existing tool: Clippy and rustc lints

- **Description:** `clippy::allow_attributes`, `clippy::allow_attributes_without_reason`,
  `unfulfilled_lint_expectations`.
- **Why rejected:** They check the whole code, not the change, and cannot see removed tests,
  lowered `[lints]` or gate files. They complement this design; DES-0006 may turn them on.

### 4.3 Use an existing tool: cargo-mutants or coverage limits

- **Description:** Measure test strength instead of reading the diff.
- **Why rejected:** Catches weak tests, but is slow and needs a full test run. A coverage
  limit is itself a gate that can be lowered. A later design may integrate cargo-mutants.

### 4.4 Freeze test files

- **Description:** Fail on any change to test files, or to hashes of protected tests.
- **Why rejected:** Blocks valid fixes and new tests in the same file; people would turn it off.

### 4.5 Agent hooks, an LLM review, or text search

- **Description:** Block edits during the agent session; ask a model to judge the diff; or
  match added and removed lines with regexes instead of parsing.
- **Why rejected:** Hooks are tied to one vendor and skip humans (principles 5 and 6). A
  model's answer is not the same every time (principle 3). Regexes cannot tell tests from
  other code, so they give too many false reports.

## 5. Testing (Required)

Tests create a temporary git repository with a Cargo workspace, commit a base, then edit.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | What is compared | Remove a test in a commit, one uncommitted, one in an untracked file; also add a test on `base` after branching. | The three removals reported; the change on `base` not reported. | R-001 |
| T-002 | Read-only | Run all rules; compare refs, index, files and a log of git calls. | Nothing changed; no `fetch`. | R-002 |
| T-003 | Base problems | No git on `PATH`; no repository; `base = "nope"`; shallow clone; unrelated histories. | `error` with help each time. | R-003 |
| T-004 | Parse error | A changed `.rs` file with a syntax error. | Both Rust rules `error`, naming the file. | R-004 |
| T-005 | Policy weakened | Lower a level; remove a rule entry that was above its default; add an exception; change `base`. | One problem each, line in the message. | R-005 |
| T-006 | No base policy | Base has no `foundry.toml`; new file sets a rule to `allow`. | Reported as lowered from its default. | R-005 |
| T-007 | Policy not excepted | Add an exception for `integrity.foundry-policy` with `path = "**"`. | Problems not excepted; rule `failed`. | R-006 |
| T-008 | Policy-only change | Lower a level and edit `clippy.toml`, no other file; then add one `.rs` change. | First: notes, `passed`. Second: problems. | R-007 |
| T-009 | Test changes | One case per row of the `integrity.tests` table, including a deleted file and a removed assertion inside a nested macro. | One problem each, right location. | R-008 |
| T-010 | Cargo test targets | Add `autotests = false`; add `test = false`; remove a `[[test]]`. | One problem each. | R-008 |
| T-011 | Moved test | Move a test from `src/lib.rs` to `tests/it.rs`. | No problem; "moved" note. | R-009 |
| T-012 | Changed test | Change an expected value in an existing test. | No problem; test listed in the note. | R-010 |
| T-013 | New suppression | Add `#[allow(clippy::unwrap_used)]`, `#![expect(dead_code)]`, and one inside `cfg_attr`. | One problem per lint, at the new line. | R-011 |
| T-014 | Lints lowered | `[workspace.lints]`: `deny` to `warn`; remove a lint; remove `workspace = true`. | One problem each, at the key's line. | R-011 |
| T-015 | Moved suppression | Move an `#[allow]` to another item in the same file; remove another. | No problems. | R-012 |
| T-016 | Gate files | Change a workflow, delete `deny.toml`, rename `Makefile`. | One problem per file. | R-013 |
| T-017 | Defaults | No integrity rule listed in `foundry.toml`; add an exception, and one weakening of each other kind. | Policy rule fails (exit 1); the other three show `warn` problems. | R-014 |
| T-018 | Same output | Run twice, and from a copy of the repository at another path, JSON and human. | Byte-identical. | R-015 |

## 6. FAQ

**Q: Test tampering has the best evidence. Why is `integrity.tests` only `warn`?**

A: Most test changes are valid, and in merged PRs humans change tests more than agents
do. A warning reaches the agent and the reviewer without blocking. Projects that want a
gate set it to `deny`.

## 7. Open Questions

1. Should the result of `integrity.foundry-policy` use the stronger of its level at base
   and now, and run even when set to `allow` in the same change? This needs a DES-0001
   change: today the engine alone decides levels. — maintainers
2. Should CI set `base` from outside the repository (a `--base` flag or an environment
   variable), so a change cannot edit its own comparison? DES-0001 R-003 allows only
   `foundry.toml` as input. — maintainers
3. Should `base` be one shared setting instead of four parameters, and should projects
   add their own gate files? Both need DES-0001 changes (a new key; a list parameter
   type). — maintainers
4. Should `#[rstest]`, `#[test_case]` and `proptest!` count as tests? — implementers

## 8. Decision (Required)

- **Outcome:**
- **Date:**
- **Decided by:**
- **Rationale:**
- **Conditions / follow-ups:**
