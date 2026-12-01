# DES-0002: Policy diff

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

- **Measured, on a benchmark.** On tasks whose tests contradict the spec, models "passed"
  50–76% of the time by cheating. Claude models mostly edited the tests
  ([ImpossibleBench, 2025](https://arxiv.org/abs/2510.20270)).
- **One report, 7 users agree.** An agent changed a Makefile to run only "safe-tests"
  ([claude-code #319](https://github.com/anthropics/claude-code/issues/319)).
- **One report.** An agent added `# noqa` although the project's instructions banned it
  ([claude-code #7083](https://github.com/anthropics/claude-code/issues/7083)).
- **Counterevidence.** In 114K merged Java PRs, agent PRs changed and deleted tests less
  often than human PRs, so review catches much of it
  ([Milanese et al., 2026](https://arxiv.org/abs/2610.35297)).

## 2. Problem Definition (Required)

A change can make `cargo foundry check` pass by weakening `foundry.toml` instead of fixing
the code: lower a rule from `deny` to `warn`, add an exception, or change a parameter. The
run is green, and green is what the agent reports. The edit is a few lines in a large diff.

Weakening the policy is sometimes right. It should be a visible decision, not a side
effect of a code change.

### 2.1 Goals (Required)

- Report every change that makes `foundry.toml` weaker than on the base branch.
- Fail by default, with a clear way to accept an intended change.
- Nothing in `foundry.toml` can turn the comparison off.
- Same result for the same base commit and files; local git only, no network.

### 2.2 Non-goals

- Weakened tests, `#[allow]`, lint config, CI files and instruction files. Use
  [Discipline](https://github.com/orieg/discipline), which checks these in diffs.
- Judging whether a change is right. The command only makes it visible.
- Changes Foundry makes itself, such as a new default level after an upgrade.

## 3. Solution (Required)

### 3.1 Overview

A new command compares `foundry.toml` with its version on the base branch:

```
cargo foundry policy-diff --base REV [--accept] [--format human|json] [--manifest-path PATH]
```

It is a command, not a rule, so `foundry.toml` cannot turn it off. `check` does not
change.

```
$ cargo foundry policy-diff --base origin/main
WEAKER  `example.no-todo` lowered from deny to warn
  --> foundry.toml:6
WEAKER  new exception for `example.no-todo` on `crates/**`: "later"
  --> foundry.toml:14
WEAKER  `example.max-size` parameter `limit` changed from 500 to 800
  --> foundry.toml:9

Result: WEAKER. 3 changes. Undo them and fix the code, or ask a maintainer to accept them.
```

### 3.2 Detailed design (Required)

#### What is compared

- **Current:** `<root>/foundry.toml` on disk, including uncommitted edits. The root and
  the cargo program are found as in DES-0001.
- **Base:** the same file at the merge base of `REV` and `HEAD`. The merge base is the
  newest commit both share, so changes made only on `REV` do not count.
- A missing file on either side is the default config.
- An unlisted rule has its default level and default parameters.

#### What counts as weaker

Reported:

- A rule's level is lower (`allow` < `warn` < `deny`). Removing a `deny` entry counts
  when the default is lower.
- An exception whose `(rule, path)` pair is not at base. Any changed path counts as new,
  even a narrower one: Foundry cannot compare globs.
- A parameter value differs from base. Foundry cannot tell which way is stricter.

Not reported:

- A raised level, a removed exception, a changed reason.
- Changes in order, comments, or `"deny"` vs `{ level = "deny" }`.

#### Output

- Each change gives `foundry.toml` and its line. A removed entry gives the base line,
  marked `(base)`.
- Changes are sorted by line, then message. Base lines come last.
- Human output may change between releases, as in DES-0001.
- JSON is one stable document:

```json
{
  "schema-version": 1,
  "status": "weaker",
  "changes": [
    {
      "kind": "level-lowered",
      "rule": "example.no-todo",
      "message": "`example.no-todo` lowered from deny to warn",
      "location": { "file": "foundry.toml", "line": 6, "base": false }
    }
  ],
  "notes": [],
  "errors": []
}
```

- `status` is `passed`, `weaker`, `accepted` or `error`.
- `kind` is `level-lowered`, `exception-added` or `parameter-changed`.
- `notes` is a list of strings.
- Each `errors` entry has the DES-0001 config error fields: `file`, `line`, `column`,
  `key`, `message`, `help`. Fields that do not apply, such as `key` for a git error, are
  `null`.

#### Result and exit code

| Condition | Status | Exit |
|---|---|---|
| Bad arguments, including no `--base` | — | 2 |
| No workspace, invalid current config, or git cannot compare | `error` | 2 |
| Something is weaker | `weaker` | 1 |
| Something is weaker, with `--accept` | `accepted` | 0 |
| Nothing is weaker | `passed` | 0 |

- An invalid current config gives the same errors as `check`.
- Git cannot compare when git is missing, there is no repository, `REV` is unknown, or
  there is no merge base. The error has help: "fetch the base branch; in CI use
  `fetch-depth: 0`".
- A base file that this Foundry cannot read counts as the default config, with a note.
- A base entry for a rule that no longer exists is skipped, with a note.

#### Accepting an intended change

`--accept` lists the same changes but exits 0. A project decides who may pass it. On
GitHub, the CI step adds `--accept` when the pull request has a label, and runs again when
a label is added. Anyone with triage access can add labels, so for a real gate use a
check only maintainers can approve, such as a protected environment.

#### Git use

The command runs only `git merge-base` and `git show`. It never fetches, or changes refs,
the index or files.

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | `cargo foundry` MUST provide `policy-diff`, with `--base REV` required and `--accept`, `--format human\|json` and `--manifest-path` optional. | No base, no comparison. | T-001 |
| R-002 | `policy-diff` MUST compare `<root>/foundry.toml` on disk with the same file at the merge base of `REV` and `HEAD`. A missing file on either side MUST count as the default config. | Only this branch's changes count. | T-002, T-003 |
| R-003 | `policy-diff` MUST report each lowered level, using default levels for unlisted rules. | Removing a `deny` entry is a lowered level too. | T-004 |
| R-004 | `policy-diff` MUST report each exception whose `(rule, path)` pair is not at base. | A wider path is a new exception. | T-005 |
| R-005 | `policy-diff` MUST report each parameter whose value differs from base. | Direction is unknown, so every change is shown. | T-006 |
| R-006 | `policy-diff` MUST NOT report raised levels, removed exceptions, changed reasons, or changes in order, comments or form. | Low noise. | T-007 |
| R-007 | Each change MUST give `foundry.toml` and its line, the base line for a removed entry. | Easy to find. | T-008 |
| R-008 | `policy-diff` MUST exit 1 when something is weaker, and 0 when nothing is. With `--accept` it MUST list the changes and exit 0. | Fails by default; an intended change can pass and stays visible. | T-009 |
| R-009 | No workspace, an invalid current config, or git that cannot compare MUST exit 2 with an error and help. | A comparison that did not run never passes. | T-010, T-011 |
| R-010 | An unreadable base file MUST count as the default config, and base entries for unknown rules MUST be skipped, each with a note. | An old base never blocks every change. | T-012 |
| R-011 | With `--format json`, `policy-diff` MUST print one document with the Section 3.2 fields. Output MUST follow DES-0001 R-024, R-025 and R-026. | Programs can read it; same result everywhere. | T-013 |
| R-012 | `policy-diff` MUST NOT fetch, or change refs, the index or files. | Read-only and offline. | T-014 |

### 3.4 Compatibility and migration

- Adds a command. `check` and `explain` do not change. DES-0001 requires `check` and
  `explain` but does not forbid other commands, so it needs no amendment.
- CI adds one step to pull request jobs, with the base history available:

```yaml
- uses: actions/checkout@v7
  with: { fetch-depth: 0 }
- run: cargo foundry policy-diff --base origin/${{ github.base_ref }}
```

### 3.5 Security and risk

- **CI drops the step or always passes `--accept`.** That is a CI file edit. Discipline
  or CODEOWNERS catch it.
- **An agent does not run it locally.** CI catches the change. `AGENTS.md` can tell
  agents to run it.
- **Weakening outside `foundry.toml`, such as `[lints]` in `Cargo.toml`.** Not covered;
  Discipline checks it.
- **A stricter parameter change is reported.** Accept it. Parameters change rarely.

## 4. Alternatives Considered (Required)

### 4.1 Do nothing: CODEOWNERS on `foundry.toml`

- **Description:** Require an owner's review for every `foundry.toml` edit.
- **Pros:** Built into GitHub. Still recommended.
- **Cons:** Raising a level needs the same review as lowering one. Solo maintainers have
  no second reviewer. It does not say what got weaker.
- **Why rejected:** Useful, but it does not report the weakening itself.

### 4.2 Use an existing tool: Discipline

- **Description:** Discipline reports edits to gate files in a diff, including its own
  config.
- **Pros:** Covers tests, lint config, CI and instruction files.
- **Cons:** It does not know `foundry.toml` levels and exceptions. Not yet checked if it
  can be taught (Section 6).
- **Why rejected:** Use it for everything else. This command covers the one file only
  Foundry understands.

### 4.3 A rule inside `check`

- **Description:** An `integrity.policy` rule, run by `check --base REV`.
- **Why rejected:** `foundry.toml` could set the rule to `allow`, so it needs special
  cases: it runs at its stronger level, and its problems must not be excepted. Without
  `--base`, every `check` run would be `incomplete`.

### 4.4 Report every edit to `foundry.toml`

- **Description:** No comparison of levels; any change fails.
- **Why rejected:** Raising a level would fail too. Noise teaches people to accept blindly.

## 5. Testing (Required)

Tests create a temporary git repository with a Cargo workspace and test-only rules,
commit a base, then edit `foundry.toml`. Runs pass `--base` unless the test says otherwise.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | Arguments | No `--base`; `--format xml`. | Exit 2, usage on stderr. | R-001 |
| T-002 | Merge base | Lower a level on the branch; lower another on `REV` after branching; one more uncommitted. | Branch and uncommitted changes reported; the `REV` change is not. | R-002 |
| T-003 | Missing file | Base has no `foundry.toml`, current adds an exception; then current deletes the file. | First: new exception. Second: lowered levels. | R-002 |
| T-004 | Lowered level | `deny` to `warn`; remove a `deny` entry for a rule whose default is `warn`. | One change each. | R-003 |
| T-005 | New exception | Add an exception; widen `crates/a/**` to `crates/**`. | One change each. | R-004 |
| T-006 | Parameter | Change `limit` from 500 to 800, then to 200. | One change each time. | R-005 |
| T-007 | Not weaker | Raise a level, remove an exception, change a reason, reorder keys, use table form. | `passed`, exit 0. | R-006 |
| T-008 | Location | Lower a level on line 6; remove an entry from base line 9. | Line 6; base line 9 marked `(base)`, listed last. | R-007 |
| T-009 | Exit codes | Weaker without and with `--accept`. | Exit 1 `weaker`; exit 0 `accepted`, same changes listed. | R-008 |
| T-010 | No workspace, bad config | Run in an empty folder; then current `foundry.toml` has an unknown rule. | Exit 2 each time; the config error matches `check`. | R-009 |
| T-011 | Git problems | No git on `PATH`; no repository; `--base nope`; shallow clone; unrelated histories. | Exit 2 with help each time. | R-009 |
| T-012 | Old base | Base file is bad TOML; then it names an unknown rule. | Default config, or entry skipped; one note each. | R-010 |
| T-013 | JSON and same output | Passed, weaker and error runs in JSON; repeat from another path, with and without `NO_COLOR`. | One parseable document each with all fields; byte-identical runs; no color. | R-011 |
| T-014 | Read-only | Fake `git` logs its calls; compare refs, index and files. | Only `merge-base` and `show`; nothing changed. | R-012 |

## 6. Decision (Required)

- **Outcome:**
- **Date:**
- **Decided by:**
- **Rationale:**
- **Conditions / follow-ups:** Check whether Discipline can be set up to understand
  `foundry.toml`. If it can, reconsider this command.
