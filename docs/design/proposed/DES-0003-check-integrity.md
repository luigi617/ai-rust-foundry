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

[DES-0001](../accepted/DES-0001-cli-config-and-check-model.md) defines `foundry.toml`,
levels, statuses, path exceptions and output; a problem with no file cannot be excepted
(R-018). A check only helps while it stays strong, so weakening one must never happen
quietly. Reports on AI-written code show:

| Problem | Evidence | What a repository check can do |
|---|---|---|
| Tests deleted, skipped or stubbed | Measured: on tasks whose tests contradict the spec, models "passed" 50–76% of the time, Claude mostly by editing tests ([ImpossibleBench](https://arxiv.org/abs/2510.20270)). Also seen in user reports ([claude-code #45550](https://github.com/anthropics/claude-code/issues/45550)). | Report removed, ignored and turned-off tests. |
| Lint checks silenced | Several user reports, other languages only (`# noqa`, [claude-code #7083](https://github.com/anthropics/claude-code/issues/7083); `as any`). No Rust `#[allow]` report found. | Report new `#[allow]` and weaker `[lints]`. |
| Gates changed | Anecdotal: a Makefile changed to run only "safe-tests" ([claude-code #319](https://github.com/anthropics/claude-code/issues/319)). No source for CI or coverage edits. | Report changed gate files and `foundry.toml`. |
| False success claims | User reports: made-up fixes and commit hashes ([claude-code #5320](https://github.com/anthropics/claude-code/issues/5320)), "tests not run" ([codex #8432](https://github.com/openai/codex/issues/8432)). | Nothing new: a check that did not run is never shown as passed. |

**Counterevidence.** In 114K merged PRs in 391 Java repos, agent PRs changed and deleted
tests less often than human PRs in the same repo (odds ratio 0.5–0.77)
([Milanese et al., 2026](https://arxiv.org/abs/2610.35297)). Agents do weaken checks
during a session, but review seems to catch much of it, and humans do it too. So these
checks are review aids for every contributor, not proof of bad intent, and most default
to `warn`. The one `deny` default rests on a rule, not on evidence: a policy change gets
its own review.

## 2. Problem Definition (Required)

A change can make checks pass by weakening them: delete a test, add `#[ignore]`, remove
assertions, add `#[allow(...)]`, lower a lint level, edit a CI file, or lower a rule in
`foundry.toml`. Each is a line or two in a large diff. The run is green, and a green run
is what the agent reports. A reviewer must spot it by hand. All of these are visible in a
diff against the base branch, but no Rust tool we found reports them in one check.

### 2.1 Goals (Required)

- Show every likely weakening of tests, lint settings, gate files and `foundry.toml`,
  compared with a base revision, in the normal `cargo foundry check` run.
- Same result for the same base commit, working tree and config; local git only, no network.
- Low noise: report only what the change removed or weakened, never what was already there.
- A weakened `foundry.toml` fails by default, unless it is a policy-only change
  or the same change also lowers this rule (open question 2).

### 2.2 Non-goals

- Proving intent, or blocking test edits: most test changes are right.
- Judging if a changed assertion is weaker, or finding special-cased inputs: not deterministic.
- Checking agent claims in chat or PR text: the Foundry result is the evidence.
- Test strength (mutation testing, coverage): existing tools do it (4.2).
- Agent settings, hooks and sandboxing: vendor-specific, not repository checks.
- Banning `#[allow]` or requiring a reason: Clippy lints do it (4.2).

## 3. Solution (Required)

### 3.1 Overview

Four new rules, with no parameters. Each compares the working tree with the merge base of
`--base REV` and `HEAD`, for example `cargo foundry check --base origin/main`.

| Rule | Reports | Default |
|---|---|---|
| `integrity.foundry-policy` | Lowered levels, new exceptions and changed parameters in `foundry.toml` | `deny` |
| `integrity.tests` | Removed, ignored or turned-off tests, and fewer assertions | `warn` |
| `integrity.suppressions` | New `#[allow]` / `#[expect]` and weaker `[lints]` | `warn` |
| `integrity.gates` | Changed CI, tool config, build-command and agent instruction files | `warn` |

`--base` is a new `check` flag, not a `foundry.toml` key, so a change cannot edit its own
comparison. Without `--base`, each rule is `not-run` with the reason "no `--base` given",
so a run with no setup still exits 0. Both need a DES-0001 change (open question 1).

### 3.2 Detailed design (Required)

#### Comparing with the base

Changed files are committed, uncommitted and untracked (not ignored) files under the
workspace root, with renames found. Base content comes from git, current content from
disk. Git runs with fixed rename, quoting and diff settings and only the repository's own
ignore files, so user git config does not change the result. It never prompts, fetches,
or changes refs, index or files. Problems are sorted by file, line and message.

Missing git, no repository, an unknown `--base` (for example in a shallow CI clone) or no
merge base gives `error` with help such as "`git fetch origin main`, or use
`fetch-depth: 0` in CI". Rust files are parsed with `syn`; a changed `.rs` file that does
not parse makes the two Rust rules `error`, naming the file. A reported change needs no
exception: once reviewed and merged, it is part of the base and no longer reported.

**Policy-only change.** Every changed file is `foundry.toml`, a gate file, or a
`Cargo.toml` with edits only in `[lints]` or `[workspace.lints]`. Then
`integrity.foundry-policy`, `integrity.gates` and the `[lints]` part of
`integrity.suppressions` report notes, not problems. A weakening then needs its own
reviewed change, and cannot be hidden in the same change as the code it allows.

#### `integrity.foundry-policy`

Compares the parsed `foundry.toml` at the merge base with the current one. Key order,
comments and `"deny"` vs `{ level = "deny" }` do not matter. An unlisted rule has its
default level and parameters. If base has no `foundry.toml`, or it is not valid for the
current Foundry (bad TOML, unknown `schema-version`), the base is the default config, with
a note. Base entries for rules that no longer exist are skipped, with a note. Raising a
level or removing an exception is not reported. Problems have no file location, so no
exception can hide them (DES-0001 R-018).

| Change | Example message |
|---|---|
| A rule's level is lower (`allow` < `warn` < `deny`) | ``foundry.toml:6: rule `tool.clippy` lowered from deny to warn`` |
| A new exception: a `(rule, path)` pair not at base | ``foundry.toml:14: new exception for `arch.crate-deps` on `crates/**`: <reason>`` |
| A parameter changed, in either direction (Foundry does not know which way is stricter) | ``foundry.toml:9: `docs.size` parameter `limit` changed from 100 to 200`` |
| A `[[boundaries]]` entry or `deny` name removed, or `include-dev` turned off (if DES-0002 is accepted) | ``foundry.toml:21: boundary `domain` no longer denies `app` `` |

- For a removed entry the line is from the base file: ``foundry.toml:6 (base): ...``.
- Help: "Undo this and fix the code. If it is intended, put it in a change of its own."

#### `integrity.tests`

A test is a function with an attribute whose last path segment is `test` (`#[test]`,
`#[tokio::test]`). Its ID is file, module path and name, for example
`crates/app/src/parser.rs::tests::rejects_empty`. Tests in a renamed file keep their ID.

| Change, in changed `.rs` files | Location |
|---|---|
| Test removed (also when its file is deleted) | file, no line |
| `mod name;` removed while its file still holds tests | parent file, no line |
| `#[ignore]` or `#[should_panic]` added | the test's line |
| `#[cfg(...)]` or `#[cfg_attr(...)]` added on a test or test module; `#[cfg(test)]` is not reported | the attribute's line |
| Fewer assertion macros (`assert*!`, `debug_assert*!`, `prop_assert*!`) in a test | the test's line |
| `cfg!(test)` or `cfg(not(test))` added in non-test code | the line |
| In changed `Cargo.toml`: `autotests = false` or `test = false` added, `[[test]]` removed | the key's line |

- **Moved test.** A removed test is a note, "moved: `<old ID>` to `<new ID>`", only when
  exactly one test with the same function name is added and it has at least as many
  assertion macros. Each added test matches at most one removed test.
- Help: "Restore the test, or say in the change why it is no longer needed."

#### `integrity.suppressions`

Counts lint-silencing attributes per file and lint name, at base and now: `allow` and
`expect`, outer and inner (`#![allow]`), and inside `cfg_attr`. Each lint whose count in a
file went up is one problem, at the line of a new attribute from the diff, or no line when
not known. An attribute moved within a file, or removed, is not reported; one moved to
another file is.

In changed `Cargo.toml` files, `[lints]` and `[workspace.lints]`: a level lowered
(`allow` < `warn` < `deny` < `forbid`), a new entry at `allow`, a removed entry that was
above `allow`, or `workspace = true` removed, at the key's line (the table's line for a
removal). Help: "Fix the code the lint reports. If the lint is wrong here, add a `reason`
so the reviewer sees why. This stays a warning until merged."

#### `integrity.gates`

One problem per added, changed, deleted or renamed gate file, with the file and no line.
Foundry cannot tell if a script edit makes a gate weaker, so every change is reported.
Gate files, relative to the workspace root:

- CI: `.github/workflows/**`, `.github/actions/**`, `.gitlab-ci.yml`, `.pre-commit-config.yaml`.
- Tools: `[.]clippy.toml`, `[.]rustfmt.toml`, `deny.toml`, `.config/nextest.toml`,
  `rust-toolchain[.toml]`, `.cargo/config[.toml]`, `Makefile`, `justfile`, `Justfile`.
- Review and agents: `CODEOWNERS` (root, `.github/`, `docs/`), `AGENTS.md`, `CLAUDE.md`,
  `.github/copilot-instructions.md`.

Help: "Check that no step or check was removed or made weaker."

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | Each `integrity.*` rule MUST compare the working tree, including uncommitted and untracked, not ignored files, with the merge base of `--base` and `HEAD`, and MUST NOT fetch or change refs, the index or files. | Only this change counts, before commit too; offline and read-only. | T-001, T-002 |
| R-002 | Without `--base`, each `integrity.*` rule MUST be `not-run` with a reason. | Works with no setup; a skip is never a pass. | T-003 |
| R-003 | Missing git, no repository, an unknown `--base` or no merge base MUST give `error` with help. | A check that could not run never passes. | T-004 |
| R-004 | A changed `.rs` file that does not parse MUST make `integrity.tests` and `integrity.suppressions` `error`, naming the file. | A parse failure must not hide a removal. | T-005 |
| R-005 | `integrity.foundry-policy` MUST report each lowered level, new `(rule, path)` exception, changed parameter and weakened boundary, as problems with no file location. | Policy changes are visible and cannot be excepted. | T-006, T-007 |
| R-006 | `integrity.foundry-policy` MUST compare with the default config when base has no valid `foundry.toml`, and MUST skip base entries for unknown rules, with a note each time. | An old or broken base never blocks every change. | T-008 |
| R-007 | In a policy-only change, `integrity.foundry-policy`, `integrity.gates` and the `[lints]` part of `integrity.suppressions` MUST report notes instead of problems. | A policy change in its own review passes. | T-009, T-010 |
| R-008 | `integrity.tests` MUST report each change listed in the `integrity.tests` table (3.2). | Covers removed, ignored and turned-off tests. | T-011 |
| R-009 | `integrity.tests` MUST report a removed test as moved, in a note, only when the moved-test match in 3.2 holds. | Moving a test is not weakening; an empty copy is. | T-012 |
| R-010 | `integrity.tests` SHOULD list changed existing tests in one note, and MAY cap the list at 50 names. | Shows edited expectations. | T-013 |
| R-011 | `integrity.suppressions` MUST report each lint whose `allow`/`expect` count in a file went up and each weaker `[lints]` entry listed in 3.2, and MUST NOT report attributes removed or moved within a file. | Covers silenced lints with low noise. | T-014, T-015 |
| R-012 | `integrity.gates` MUST report each added, changed, deleted or renamed gate file. | Covers changed gates. | T-016 |
| R-013 | `integrity.foundry-policy` MUST default to `deny`; the other three MUST default to `warn`. | Review aids, not proof (section 1). | T-017 |
| R-014 | The same base commit, working tree and config MUST give byte-identical output, whatever the user's git config. | Local and CI match (DES-0001 R-025). | T-018 |

### 3.4 Compatibility and migration

- New rules and a new `--base` flag; nothing to migrate. CI needs the base history:
  `fetch-depth: 0` with `actions/checkout`, and `--base origin/${{ github.base_ref }}` for
  pull requests. `explain` says this.
- **Cost.** With `--base`, a new exception for any rule fails unless it is in a
  policy-only change. So an exception takes two changes: `foundry.toml` first, then the
  code. A valid test removal under `"integrity.tests" = "deny"` works the same way; after
  merge, the exception shows as unused and is removed.
- A new `#[allow]` is a warning, and a new exception (for example to allow `unsafe` in one
  crate) fails unless it is in its own change. This is intended: policy changes get their
  own review.
- Three rules default to `warn`, but DES-0001 3.4 says new rules default to `deny`
  (open question 1).

### 3.5 Security and risk

| Risk | Mitigation |
|---|---|
| A change sets `integrity.foundry-policy` to `warn` (reported, does not fail) or `allow` (only shown as disabled). | CODEOWNERS on `foundry.toml`. Open question 2. |
| CI omits `--base`, so the rules never run. | `not-run` is in every report and the run is `incomplete`. |
| Noise teaches people to ignore warnings. | Only removals and new suppressions are reported; defaults are `warn`. |
| Missed: tests made by macros, a crate removed from `members`, scripts CI calls (`xtask/`, `scripts/`), files outside the root. A pass is read as "tests are good". | `explain` states these limits. |

## 4. Alternatives Considered (Required)

### 4.1 Do nothing: code review, CODEOWNERS, Danger or Discipline

- **Description:** Reviewers read the diff; CODEOWNERS guards gate files (still
  recommended for `foundry.toml` and CI). Danger runs project-written rules on a PR diff;
  Discipline guards gate files.
- **Why rejected:** CODEOWNERS works per file and cannot see a removed test or a new
  `#[allow]`. Danger and Discipline need per-project setup and do not know Rust tests or
  `foundry.toml`. Agents get nothing before review.

### 4.2 Use existing tools: Clippy lints, cargo-mutants, coverage limits

- **Description:** `clippy::allow_attributes(_without_reason)` and
  `unfulfilled_lint_expectations` flag `#[allow]`. cargo-mutants measures test strength;
  `cargo mutants --in-diff` tests only changed code.
- **Why rejected:** The lints check all the code, not the change. cargo-mutants catches weak
  tests, which this design does not, but runs the tests many times. None sees removed tests,
  lowered `[lints]` or gate edits, and a coverage limit is itself a gate that can be
  lowered. They complement this design; a separate design could integrate cargo-mutants.

### 4.3 Frozen tests, agent hooks, LLM review or regexes

- **Description:** Fail on any test file change; block edits in the agent session; ask a
  model to judge the diff; or match lines with regexes.
- **Why rejected:** Frozen tests block valid fixes, so people turn them off. Hooks are tied
  to one vendor and skip humans; the same rules must apply to every agent and person. A
  model's answer is not the same every time; a required check must be.
  Regexes cannot tell tests from other code.

## 5. Testing (Required)

Tests create a temporary git repository with a Cargo workspace, commit a base, then edit.
Each run passes `--base` unless the test says otherwise.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | What is compared | Remove a test in a commit, one uncommitted, one in an untracked file, one in an ignored file; add a test on base after branching. | The three removals reported; ignored file and base change not reported. | R-001 |
| T-002 | Read-only | Run all rules; compare refs, index, files and a log of git calls. | Nothing changed; no `fetch`. | R-001 |
| T-003 | No base | Run without `--base`, with all rules at `deny`. | Four `not-run` with reason; `incomplete`; exit 0. | R-002 |
| T-004 | Base problems | No git on `PATH`; no repository; `--base nope`; shallow clone; unrelated histories. | `error` with help each time. | R-003 |
| T-005 | Parse error | A changed `.rs` file with a syntax error. | Both Rust rules `error`, naming the file. | R-004 |
| T-006 | Policy weakened | Lower a level; remove an entry above its default; add an exception; change a parameter; remove a boundary. | One problem each, no file; removed entry uses the base line. | R-005 |
| T-007 | Policy not excepted | Add an exception for `integrity.foundry-policy` with `path = "**"`. | Problems not excepted; rule `failed`. | R-005 |
| T-008 | Bad base policy | Base has no `foundry.toml`; then bad TOML; then a rule that no longer exists. | Compared with defaults, or entry skipped; a note each time. | R-006 |
| T-009 | Policy-only change | Lower a level and edit `clippy.toml`; then only `[lints]` in `Cargo.toml`; then add a `.rs` change. | First two: notes, `passed`. Third: problems. | R-007 |
| T-010 | Two-step removal | `integrity.tests` at `deny`. A policy-only change adds an exception for a file; the next change removes a test in it. | Both pass; the removal is excepted. | R-007 |
| T-011 | Test changes | One case per row of the `integrity.tests` table, a deleted file, an assertion in a nested macro, a new `#[cfg(test)]` module. | One problem each, right location; `#[cfg(test)]` not reported. | R-008 |
| T-012 | Moved test | Move a test from `src/lib.rs` to `tests/it.rs`; then delete a test and add an empty one with the same name. | First: "moved" note. Second: removal reported. | R-009 |
| T-013 | Changed test | Change an expected value in an existing test. | No problem; test listed in the note. | R-010 |
| T-014 | Suppressions | Add `#[allow(clippy::unwrap_used)]`, `#![expect(dead_code)]`, one in `cfg_attr`, one with no known line; move an `#[allow]` to another file, one within a file; remove one. | One problem per added or cross-file lint, at the new line or no line; none for the rest. | R-011 |
| T-015 | Lints weakened | `deny` to `warn`; new entry at `allow`; remove a `deny` entry; remove an `allow` entry; remove `workspace = true`. | One problem each, except the removed `allow` entry. | R-011 |
| T-016 | Gate files | Change a workflow and `AGENTS.md`, delete `deny.toml`, rename `Makefile`. | One problem per file. | R-012 |
| T-017 | Defaults | No `integrity.*` rule in `foundry.toml`. Add one exception, remove a test, add an `#[allow]`, edit `Makefile`. Then also set `integrity.foundry-policy` to `warn`. | `integrity.foundry-policy` fails (exit 1); the other three report `warn` problems. Then all `warn`, exit 0. | R-013 |
| T-018 | Same output | Run twice, from a copy at another path, and with another global gitignore and rename settings; JSON and human. | Byte-identical. | R-014 |

## 6. Open Questions

1. **DES-0001 amendment.** This design needs: a `check --base REV` flag; rules that
   return `not-run` with a reason; rules that default to `warn` with a stated reason,
   though DES-0001 3.4 says `deny`; and rule read access to the config, the
   registry defaults and a `foundry.toml` parser for text, since `CheckContext` gives only
   root, cargo and params (DES-0002). — maintainers
2. Should `integrity.foundry-policy` use the stronger of its level at base and now, and
   run even when set to `allow` in the same change? Today the engine alone sets levels.
   — maintainers
3. Should projects add their own gate files? This needs list parameters in DES-0001. — maintainers
4. Should `#[rstest]`, `#[test_case]` and `proptest!` count as tests? — implementers

## 7. Decision (Required)

- **Outcome:**
- **Date:**
- **Decided by:**
- **Rationale:**
- **Conditions / follow-ups:**
