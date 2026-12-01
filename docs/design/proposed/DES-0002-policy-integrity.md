# DES-0002: Policy integrity

| Field | Value |
|---|---|
| Status | Proposed |
| Author(s) | AI-Rust-Foundry maintainers |
| Created | 2026-12-01 |
| Supersedes | — |
| Superseded by | — |
| Amends | — |
| Amended by | — |

## 1. Background / Context (Required)

[DES-0001](../accepted/DES-0001-cli-config-and-check-model.md) puts every rule's level,
parameters and exceptions in one file, `foundry.toml`. One edit to that file can turn
any rule off. DES-0001 shows disabled rules and exceptions in the report, but a reviewer
must still notice that they are new.

Agents weaken the check that blocks them:

| Evidence | Strength |
|---|---|
| On tasks whose tests contradict the spec, models "passed" 50–76% of the time by cheating; Claude models mostly by editing the tests ([ImpossibleBench, 2025](https://arxiv.org/abs/2510.20270)). | Measured, on a benchmark |
| An agent changed a Makefile to run only "safe-tests" ([claude-code #319](https://github.com/anthropics/claude-code/issues/319)). | One report, 7 users agree |
| An agent added `# noqa` although the project's instructions banned it ([claude-code #7083](https://github.com/anthropics/claude-code/issues/7083)). | One report |
| In 114K merged Java PRs, agent PRs changed and deleted tests less often than human PRs ([Milanese et al., 2026](https://arxiv.org/abs/2610.35297)). | Counterevidence: review catches much of it |

No source covers `foundry.toml`, since Foundry is new. The pattern is the same: an agent
can lower a level as easily as it can delete a test.

## 2. Problem Definition (Required)

A change can make `cargo foundry check` pass by weakening `foundry.toml` instead of fixing
the code: lower a rule from `deny` to `warn`, add an exception, or change a parameter. The
run is green, and green is what the agent reports. The edit is a few lines in a large diff.

Weakening the policy is sometimes right. It should be a visible decision, not a side
effect of a code change.

### 2.1 Goals (Required)

- Report every change that makes `foundry.toml` weaker than on the base branch.
- Fail by default, with a clear way to accept an intended change.
- Same result for the same base commit and files; local git only, no network.

### 2.2 Non-goals

- Weakened tests, `#[allow]`, lint config, CI files and instruction files. Use
  [Discipline](https://github.com/orieg/discipline), which checks these in diffs.
- Judging whether a change is right. The rule only makes it visible.
- Changes Foundry makes itself, such as a new default level after an upgrade.

## 3. Solution (Required)

### 3.1 Overview

One new rule, `integrity.policy`, default level `deny`, no parameters.

```
cargo foundry check --base origin/main
```

The rule compares the current `foundry.toml` with `foundry.toml` at the merge base of
`origin/main` and `HEAD`. Each weakening is a problem:

```
FAIL   integrity.policy  (deny)  2 violations
  deny: `example.no-todo` lowered from deny to warn (foundry.toml:6)
    help: Undo this and fix the code. If it is intended, run with --accept-policy-changes.
  deny: new exception for `example.no-todo` on `crates/**` (foundry.toml:14): "later"
```

### 3.2 Detailed design (Required)

#### What counts as weaker

Both sides are read as configs. A missing file is the default config (DES-0001). An
unlisted rule has its default level and default parameters.

| Change | Reported |
|---|---|
| A rule's level is lower (`allow` < `warn` < `deny`) | Yes |
| An exception whose `(rule, path)` pair is not at base | Yes |
| A parameter value differs from base | Yes. Foundry cannot tell which way is stricter. |
| A level raised, an exception removed, a reason changed | No |
| Order, comments, `"deny"` vs `{ level = "deny" }` | No |

#### Problems

- A problem has no file, so no exception can hide it (DES-0001 R-018).
- The message names the `foundry.toml` line. For a removed entry it names the base line:
  `` (foundry.toml:6 at base) ``.
- Problems are sorted by line, then message.

#### Accepting an intended change

`check --accept-policy-changes` reports each weakening as a note instead of a problem.
The rule then passes, and the changes are still shown. A project decides who may pass the
flag, for example a CI job that runs only when a maintainer adds a label.

#### Its own level

`integrity.policy` runs at the stronger of its level at base and its current level. So
setting it to `allow` in the same change does not turn it off; it is reported as a
lowered level.

#### Cases

| Case | Result |
|---|---|
| No `--base` | `not-run`. The run is `incomplete`, exit 0 (DES-0001). |
| Git missing, not a repository, unknown `--base`, no merge base | `error`, with help: "fetch the base branch; in CI use `fetch-depth: 0`". |
| Base `foundry.toml` is invalid for this Foundry | Base is the default config, with a note. |
| Base names a rule that no longer exists | That entry is skipped, with a note. |

The rule runs `git merge-base` and `git show`. It never fetches or changes refs, the index
or files.

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | With `--base REV`, `integrity.policy` MUST compare the current config with `foundry.toml` at the merge base of `REV` and `HEAD`. A missing file on either side MUST count as the default config. | Only this change counts. | T-001, T-002 |
| R-002 | The rule MUST report each rule whose level is lower than at base, using default levels for unlisted rules. | Removing a `deny` entry is a lowered level too. | T-003 |
| R-003 | The rule MUST report each exception whose `(rule, path)` pair is not at base. | A wider path is a new exception. | T-004 |
| R-004 | The rule MUST report each parameter whose value differs from base. | Direction is unknown, so every change is shown. | T-005 |
| R-005 | The rule MUST NOT report raised levels, removed exceptions, changed reasons, or changes in order, comments or form. | Low noise. | T-006 |
| R-006 | Problems MUST have no file and MUST name the `foundry.toml` line in the message, the base line for a removed entry. | No exception can hide them; easy to find. | T-007 |
| R-007 | With `--accept-policy-changes`, weakenings MUST be notes, not problems. | An intended change can pass and stays visible. | T-008 |
| R-008 | The rule MUST run at the stronger of its base level and its current level. | The rule cannot turn itself off. | T-009 |
| R-009 | Without `--base`, the rule MUST be `not-run`. | A skip is never a pass. | T-010 |
| R-010 | Missing git, no repository, an unknown `--base` or no merge base MUST give `error` with help. | A check that could not run never passes. | T-011 |
| R-011 | An invalid base `foundry.toml` MUST count as the default config, and base entries for unknown rules MUST be skipped, each with a note. | An old base never blocks every change. | T-012 |
| R-012 | The rule MUST NOT fetch, or change refs, the index or files. | Read-only and offline. | T-013 |

### 3.4 Compatibility and migration

- `check` gains `--base REV` and `--accept-policy-changes`. This changes DES-0001
  (Section 6).
- Runs without `--base` are now `incomplete`. CI adds `--base` and needs the base
  history: `fetch-depth: 0` with `actions/checkout`.
- The rule needs the raw `foundry.toml` text and the rules' default levels. Today
  `CheckContext` gives only root, cargo and parameters; it gains both.

### 3.5 Security and risk

| Risk | Mitigation |
|---|---|
| CI drops `--base` or always passes `--accept-policy-changes`. | That is a CI file edit: Discipline or CODEOWNERS catch it. `not-run` is always shown. |
| Weakening in a file other than `foundry.toml`, such as `[lints]` in `Cargo.toml`. | Not covered: Discipline checks it. |
| A parameter change that is stricter is reported. | Accept it with the flag. Parameters change rarely. |

## 4. Alternatives Considered (Required)

### 4.1 Do nothing: CODEOWNERS on `foundry.toml`

- **Description:** Require an owner's review for every `foundry.toml` edit.
- **Pros:** Built into GitHub. Still recommended.
- **Cons:** Works per file: raising a level needs the same review as lowering one. Solo
  maintainers have no second reviewer. The agent learns nothing before review.
- **Why rejected:** It does not say what got weaker.

### 4.2 Use an existing tool: Discipline

- **Description:** Discipline reports edits to gate files in a diff, including its own
  config.
- **Pros:** Covers tests, lint config, CI and instruction files.
- **Cons:** It does not know `foundry.toml` levels and exceptions. Not yet checked if it
  can be taught (Section 7).
- **Why rejected:** Use it for everything else; this rule covers the one file only Foundry
  understands.

### 4.3 Report every edit to `foundry.toml`

- **Description:** No comparison of levels; any change is a problem.
- **Why rejected:** Raising a level would fail too. Noise teaches people to accept blindly.

### 4.4 Base set in `foundry.toml`

- **Description:** A `base` key instead of a flag.
- **Why rejected:** A change could edit its own comparison.

## 5. Testing (Required)

Tests create a temporary git repository with a Cargo workspace and test-only rules,
commit a base, then edit `foundry.toml`. Runs pass `--base` unless the test says otherwise.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | Merge base | Lower a level on the branch; also lower another level on base after branching. | Only the branch change is reported. | R-001 |
| T-002 | Missing file | Base has no `foundry.toml`, current adds an exception; then current deletes it. | First: new exception reported. Second: lowered levels reported. | R-001 |
| T-003 | Lowered level | `deny` to `warn`; remove a `deny` entry for a rule whose default is `warn`. | One problem each. | R-002 |
| T-004 | New exception | Add an exception; widen a path from `crates/a/**` to `crates/**`. | One problem each. | R-003 |
| T-005 | Parameter | Change `limit` from 500 to 800, then to 200. | One problem each time. | R-004 |
| T-006 | Not weaker | Raise a level, remove an exception, change a reason, reorder keys, use table form. | No problems; `passed`. | R-005 |
| T-007 | Location | Lower a level on line 6; remove an entry from base line 9; add an exception for `integrity.policy` with `path = "**"`. | No file; messages name line 6 and base line 9; not excepted, `failed`. | R-006 |
| T-008 | Accepted | Lower a level, run with `--accept-policy-changes`. | Note shown; `passed`; exit 0. | R-007 |
| T-009 | Turned off | Set `integrity.policy` to `allow` in the change. | Rule runs at `deny`; lowered level reported; exit 1. | R-008 |
| T-010 | No base | Run without `--base`. | `not-run`; `incomplete`; exit 0. | R-009 |
| T-011 | Git problems | No git on `PATH`; no repository; `--base nope`; shallow clone; unrelated histories. | `error` with help each time. | R-010 |
| T-012 | Old base | Base `foundry.toml` is bad TOML; then it names an unknown rule. | Default config, or entry skipped; one note each. | R-011 |
| T-013 | Read-only | Run with a fake `git` that logs its calls; compare refs, index and files. | Only `merge-base` and `show`; nothing changed. | R-012 |

## 6. Open Questions

- **DES-0001 change.** Add `--base REV` and `--accept-policy-changes` to `check`, and let
  `integrity.policy` run at the stronger of its two levels. One amendment covers all
  three. — maintainers
- **Default base.** Should `--base` default to the upstream branch, so local runs are not
  `incomplete`? — maintainers

## 7. Decision (Required)

- **Outcome:**
- **Date:**
- **Decided by:**
- **Rationale:**
- **Conditions / follow-ups:** Check whether Discipline can be set up to understand
  `foundry.toml`. If it can, reconsider this rule.
