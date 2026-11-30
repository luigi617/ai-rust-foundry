# DES-0004: Protecting the policy from weakening

| Field | Value |
|---|---|
| Status | Proposed |
| Author(s) | AI-Native Rust Foundry maintainers |
| Created | 2026-11-30 |
| Supersedes | — |
| Superseded by | — |
| Amends | — |
| Amended by | — |

## 1. Background / Context (Required)

Foundry keeps a project's engineering rules in one file, `foundry.toml`, at the workspace root. `cargo foundry check` reads it and runs the rules in it. DES-0001 covers the config format, the check model, results, exit codes and reporters. This design relies on DES-0001 for:

- the config schema (`schema-version`, `[rules]`, `[[architecture.boundaries]]`, `[[exceptions]]`) and its validation (unknown keys, unknown rule IDs, invalid levels and exceptions without a reason are config errors, exit 2);
- rule levels `allow` (disabled), `warn` and `deny`, and the documented default level of each rule;
- rule results `passed | failed | error | not-run`, diagnostics `{rule, level, message, location, help, output, excepted}`, and exit codes (0 / 1 / 2);
- the `notes` array on each rule result, always present and possibly `[]` (DES-0001 3.2.3, 3.2.4);
- `location { file, line }`, where `line` is a 1-based number or `null` (DES-0001 3.2.3, 3.2.4);
- `RuleError { reason, help }` for `error` results, shown as `error` and `error-help` (DES-0001 3.2.3, R-034);
- `RuleOutcome.level_override`, which lets a rule raise, never lower, its own level (DES-0001 R-062);
- rules that do not accept exceptions (DES-0001 R-063), and disabled notices (DES-0001 R-064);
- `cargo foundry check` without a `foundry.toml` is a config error, exit 2 (DES-0001 R-007), and disabled rules are listed under `disabled` (DES-0001 R-032).

The charter names a known agent failure: agents "sometimes make a failing check pass by weakening it instead of fixing the code" (charter section 1). Goal G1 asks Foundry to stop changes that quietly break quality gates, "including an agent weakening a check so it passes". Principle 8 says rule changes "get their own review" and "can never happen quietly". Principle 9 says exceptions must be visible.

The policy lives in a file in the repository, so anyone who can change code can also change the policy. The easiest way to make `cargo foundry check` pass is often to lower `"tool.clippy" = "deny"` to `"warn"`, add an `[[exceptions]]` entry, or delete a boundary. Git keeps the earlier version of the file, so Foundry can compare the two.

## 2. Problem Definition (Required)

A change can weaken `foundry.toml` in the same commit that adds the code the policy would have rejected. Nothing in the check run shows this. The run passes, and the weakening is one line in a diff that reviewers can miss, especially in large agent-written changes. An agent running `cargo foundry check` locally gets a passing result and has no reason to tell anyone it lowered a rule.

This affects maintainers who review agent work (they lose trust in a green check) and agents themselves (they get no signal that weakening the policy is not an acceptable fix). It matters now because the MVP adds blocking rules (`arch.crate-dependency`, `tool.*`). Without this protection, those rules are only as strong as the reviewer's attention to one config file.

### 2.1 Goals (Required)

- Make every weakening of `foundry.toml`, compared with a chosen git base ref, a visible, failing result in `cargo foundry check`, both locally and in CI.
- Give each weakening a clear message: what changed, the old and new value, and how to fix it or get it approved.
- Never report a passed result when the comparison could not be done.
- Keep the check deterministic, read-only and offline.
- Describe how a team approves an intentional weakening through normal code review.

### 2.2 Non-goals

- Preventing edits to `foundry.toml`. Foundry detects and reports. It does not lock files or control merges.
- Detecting weakening outside `foundry.toml`: `#[allow(...)]` attributes, `clippy.toml`, `rustfmt.toml`, `[lints]` in `Cargo.toml`, `#[ignore]`d or deleted tests, or edits to CI workflow files.
- Detecting weakened tests in source code.
- Authenticating who approved a change. That is the job of the code host (CODEOWNERS, branch protection).
- Fetching refs from a remote, or calling code-host APIs.
- Other MVP non-goals: `--changed` incremental mode, SARIF output, plugins.

## 3. Solution (Required)

### 3.1 Overview

The rule `integrity.policy-weakening` (default level `deny`) takes one parameter, `base`, a git revision such as `origin/main`:

```toml
[rules]
"integrity.policy-weakening" = { level = "deny", base = "origin/main" }
```

When it runs, it:

1. Resolves `base` to a commit using local git only.
2. Reads `foundry.toml` at that commit, at the workspace root's path.
3. Parses and validates that base config with the same parser as the current config.
4. Compares the parsed base config with the parsed current config (the file on disk).
5. Reports one diagnostic for each weakening. Any weakening fails the rule.

```
foundry.toml (working tree) ──parse──────────────┐
                                                 ├── compare ── diagnostics ── result
git ls-tree / git cat-file at <base> ──parse─────┘
```

### 3.2 Detailed design (Required)

#### Reading the base version

Foundry runs every git command from the workspace root (the directory with the root `Cargo.toml` and `foundry.toml`), with `GIT_TERMINAL_PROMPT=0` and `GIT_NO_LAZY_FETCH=1` set and stdin closed. The steps, in order:

1. `git version`. If git cannot be started, the result is `error`. The version is kept for step 3.
2. `git rev-parse --is-inside-work-tree`. If it does not print `true`, the result is `error`.
3. **Partial-clone guard.** Git ignores `GIT_NO_LAZY_FETCH` before version 2.44, and in a partial clone it could then download missing objects. So Foundry checks if the repository is a partial clone: `git config --get extensions.partialClone` succeeds, or `git config --type=bool --get-regexp '^remote\..*\.promisor$'` prints any `true` value. If it is a partial clone and git is older than 2.44, or the version cannot be parsed, the result is `error` with help "upgrade git to 2.44 or later, or use a full clone". This happens before any object is read.
4. `git rev-parse --verify --quiet --end-of-options <base>^{commit}` resolves the ref. If it fails, the result is `error`.
5. `git ls-tree -z <commit> -- foundry.toml`. Pathspecs are relative to the current directory, so a workspace in a subfolder of the repository works. `ls-tree` reads only tree objects.
   - Empty output: the file is **absent** at base. This is the only case that counts as absent.
   - One entry with mode `100644` or `100755` (a regular file): go to step 6 with its object ID.
   - Any other mode (`040000` directory, `120000` symlink, `160000` submodule) or a non-zero exit: `error`.
6. `git cat-file blob <oid>` reads the content. A non-zero exit (for example, a blob missing in a partial clone) is `error`. So a missing object shows up as "present" in step 5 and then fails here. It is never treated as absent.

Foundry never runs `fetch`, `pull`, `push`, `ls-remote`, `remote`, `clone` or `submodule`. It does not change the repository: no checkout, stash, index update or ref update.

The current version is the `foundry.toml` on disk that DES-0001 already loaded for this run, not the version at `HEAD`, so uncommitted local edits are checked too. Foundry compares against the tip of `base`, not the merge-base (see 4.5).

#### Parameter validation (config time)

These checks are part of DES-0001 config validation and give exit code 2:

- When the rule's level is not `allow`, `base` is required and is validated as defined in R-007 (non-empty, not starting with `-`, so it cannot be read as a git option).
- Because the default level is `deny`, leaving the rule out of `[rules]` enables it with no `base`. This is a config error, and its message says to add `base` or set the level to `"allow"`. Deleting the entry fails loudly instead of quietly turning the rule off.
- When the level is `allow`, `base` may be left out. If it is present it must be a string (a normal type check), and no other check is applied (for example `{ level = "allow", base = "" }` is valid).
- An `[[exceptions]]` entry with `rule = "integrity.policy-weakening"` is a config error, at any level. Otherwise one exception on `foundry.toml` would hide every future weakening. The rule's `accepts_exceptions` returns `false`, and DES-0001 rejects the entry (DES-0001 R-063).

#### `init`

DES-0001 owns `init`. It always writes `"integrity.policy-weakening" = { level = "deny", base = "origin/main" }`, with the comment ``# Set `base` to the branch that changes are merged into.`` from the DES-0001 template, and prints nothing about `base`. It does not ask git. Detecting the default branch (for example from `refs/remotes/origin/HEAD`) is a DES-0001 open question. A wrong `base` gives a clear `error` result (R-011).

#### Effective level of this rule

The rule's own level is part of the policy. If a change lowers it from `deny` to `warn`, the rule would report its own weakening only as a warning, and the run would exit 0. To prevent this, when the base config was read, the level used for this rule's result is the stronger of its level at base and its current level. The rule returns its base level in `RuleOutcome.level_override` (DES-0001 R-062). The engine uses it only when it is stronger, and then applies it to the result, its diagnostics, the summary and the exit code. If the current level is `allow`, the rule does not run (see 3.5).

#### What counts as a weakening

The comparison works on parsed values. Key order, whitespace, comments, and the string form vs table form of a level (`"deny"` vs `{ level = "deny" }`) do not matter. Strength order: `allow` < `warn` < `deny`. Boundary patterns and exception paths are compared as text. Foundry does not work out whether one glob covers another.

| # | Change (base → current) | Message | Help (first sentence) | Location line |
|---|---|---|---|---|
| W1 | A rule's **effective level** is lower. Effective level = explicit level, or the documented default if the rule is not listed. | `rule "<id>" lowered from <old> to <new>` | `Restore "<id>" = "<old>" and fix the findings of "<id>".` | The `"<id>"` key in `[rules]`. `null` if the rule is no longer listed. |
| W2 | A **boundary pair is removed**. Each boundary is expanded into pairs `(from, deny-entry)`. A pair present at base and missing now is reported. This covers removing a boundary, removing a `deny` entry, and any rewrite of `from` or an entry. | `boundary "<from>" no longer denies "<entry>"` | `Restore the boundary and remove the dependency instead.` | `null` (the pair no longer exists). |
| W3 | **`include-dev` is turned off.** The pair exists in at least one current boundary, at least one base boundary with the pair had `include-dev = true`, and no current boundary with the pair has `include-dev = true`. A missing `include-dev` counts as `false`. | `boundary "<from>" -> "<entry>" no longer checks dev-dependencies` | `Set include-dev = true again and remove the dev-dependency instead.` | Start of the first current boundary (in file order) with the pair, that is its `[[architecture.boundaries]]` header. |
| W4 | A **new exception**. Exceptions are identified by `(rule, path)`. A pair present now and missing at base is reported. Any path rewrite, wider or narrower, creates a new pair. A change to `reason` only is not reported. | `new exception for "<rule>" on "<path>": <reason>` | `Remove the exception and fix the code.` | Start of the exception, that is its `[[exceptions]]` header. |
| W5 | **`schema-version` changed** (in either direction). | `schema-version changed from <old> to <new>` | `Keep schema-version = <old>.` | The `schema-version` key. |

Every help string ends with the same second sentence: `If this change is intentional, put it in its own pull request for review by the owners of foundry.toml.` The same message and help strings are used in human and JSON output. Every location is `{ "file": "foundry.toml", "line": <n> | null }`, where `line` is 1-based and set as shown in the table. The file path is relative to the workspace root.

Not reported: raising a level, adding rules, boundaries or `deny` entries, turning `include-dev` on, removing exceptions, editing only an exception's reason, and formatting changes. Because patterns are compared as text, some changes that are actually stricter are still reported. Two examples are changing `from = "core"` to `from = "*"` (W2), and narrowing an exception from `crates/**` to `crates/legacy/**` (W4). This is accepted so that every implementation gives the same output. Splitting such a change into "add the new item" and then "remove the old item" avoids the report.

**Forward compatibility.** W5 and the "removed entry with a weaker default" case of W1 cannot happen in the MVP. Every MVP rule defaults to `deny`, and only `schema-version = 1` exists: version 2 in the current file is a config error, and version 2 at base is `error`. Both cases are kept so the comparison stays correct when later rules or schema versions are added. They are tested at library level (section 5).

**Order.** Diagnostics are sorted by: W5 first; then W1 by rule ID; then W2 and W3 by `(from, entry)`, with W2 before W3 for the same pair; then W4 by `(rule, path)`. All strings are compared byte by byte. The rule returns its diagnostics in this order, and the DES-0001 engine keeps it (DES-0001 R-058). The same inputs always give the same output.

**Line numbers.** The typed config parse is not changed. Locations come from a second parse of the current file that keeps source spans (`toml_edit`'s parsed document). Foundry looks up `rules."<id>"`, `schema-version`, and the i-th `architecture.boundaries` / `exceptions` table, and converts byte offsets to 1-based lines. (`toml::Spanned` is not used, because it does not work inside the untagged enum that models the two level forms.)

#### Results

| Situation | Status | Notes |
|---|---|---|
| No weakening found | `passed` | |
| `ls-tree` output is empty (file absent at base) | `passed` | `notes: ["policy introduced; no base version to compare"]` |
| One or more weakenings | `failed` | One diagnostic each |
| `git` cannot be started, or the root is not in a git work tree | `error` | `error-help`: install git / run inside a git repository |
| Partial clone and git older than 2.44 | `error` | `error-help`: upgrade git or use a full clone |
| `base` does not resolve to a commit | `error` | `error-help`: "fetch the base ref, e.g. `git fetch origin main`, or use `fetch-depth: 0` in CI" |
| `foundry.toml` at base is not a regular file, or `ls-tree` / `cat-file` fails | `error` | The error reason includes the tail of git's stderr |
| Base file is not valid UTF-8 or TOML, fails DES-0001 validation, or has an unknown `schema-version` | `error` | The error reason names the base commit and the parse error |

In the table, `error-help` is the `RuleError.help` of DES-0001 3.2.3. Every `error` result has `diagnostics: []`. As DES-0001 defines, `failed` or `error` at `deny` level gives exit code 1. In human output each note is printed as a `note:` line under the rule's result.

#### Example output

Human output (DES-0001 layout), for a change that lowers `tool.clippy` from `deny` to `warn`:

```
PASS   arch.crate-dependency       (deny)
FAIL   integrity.policy-weakening  (deny)  1 violation
  deny: rule "tool.clippy" lowered from deny to warn
    --> foundry.toml:6
    help: Restore "tool.clippy" = "deny" and fix the findings of "tool.clippy". If this
          change is intentional, put it in its own pull request for review by the
          owners of foundry.toml.
  more: cargo foundry explain integrity.policy-weakening
PASS   tool.clippy                 (warn)
PASS   tool.fmt                    (deny)
PASS   tool.test                   (deny)
disabled: (none)

Result: FAILED. deny: 1 failed.
```

JSON output (one diagnostic inside the rule's result):

```json
{
  "rule": "integrity.policy-weakening",
  "level": "deny",
  "message": "rule \"tool.clippy\" lowered from deny to warn",
  "location": { "file": "foundry.toml", "line": 6 },
  "help": "Restore \"tool.clippy\" = \"deny\" and fix the findings of \"tool.clippy\". If this change is intentional, put it in its own pull request for review by the owners of foundry.toml.",
  "output": null,
  "excepted": null
}
```

#### Approving an intentional weakening

Sometimes a weakening is right, for example a new exception for a planned migration. Foundry does not approve changes. Approval happens through the code host's normal review:

1. **CODEOWNERS.** Add `**/foundry.toml @org/policy-owners`, and protect `.github/CODEOWNERS` and the CI workflow file the same way. Turn on branch protection with "require review from Code Owners". This is the real gate: every change to the policy needs an owner's approval.
2. **Policy-only pull requests.** Put the weakening in a pull request that changes only `foundry.toml` (principle 8). On that pull request `integrity.policy-weakening` fails. This is expected, and the failure text records exactly what is weakened. All other rules' results are still shown, so reviewers can see nothing else failed.
3. **Merge.** After the owners approve, a maintainer merges using the repository's normal override for a known, expected failure (for example a branch-protection bypass for maintainers). Once it is merged, `base` contains the new policy and later pull requests pass.

The cost is a deliberate, manual step for each weakening. That cost is intended: weakenings should be rare and visible. Section 7 asks whether a lighter mechanism is needed.

For agents: lowering a rule, adding an exception or removing a boundary does not make the local run pass, and the help text says to fix the code. Turning this rule off or changing `base` is not caught locally (see 3.5). CODEOWNERS catches it on review.

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | The rule MUST read the base policy only through local git, using the steps in 3.2 ("Reading the base version"). | One source of truth that works without network access (principle 3). | T-001, T-002 |
| R-002 | Foundry MUST NOT run the git subcommands `fetch`, `pull`, `push`, `ls-remote`, `remote`, `clone` or `submodule`. | Offline and deterministic. | T-003 |
| R-003 | Foundry MUST set `GIT_TERMINAL_PROMPT=0` and `GIT_NO_LAZY_FETCH=1` for every git call. | Git never waits for input, and git 2.44+ never lazy-fetches objects. | T-003 |
| R-004 | If the repository is a partial clone and git is older than 2.44 (or its version cannot be parsed), the result MUST be `error`, before any object is read. | Older git ignores `GIT_NO_LAZY_FETCH` and could use the network (principle 11). | T-004 |
| R-005 | Foundry MUST NOT change the repository (working tree, index, refs or stash) while running this rule. | A check must be safe to run anywhere. | T-005 |
| R-006 | The current policy MUST be the `foundry.toml` on disk that was loaded for this run, not the version at `HEAD`. | Uncommitted local edits must be checked too. | T-006 |
| R-007 | When the rule's level is not `allow`, a missing or empty `base`, or a `base` that starts with `-`, MUST be a config error (exit 2). This includes leaving the rule out of `[rules]`. | Deleting the rule's entry must not quietly turn it off. Blocks git option injection. | T-007, T-008, T-009 |
| R-008 | When the rule's level is `allow`, `base` MUST NOT be checked beyond being a string if present. | A disabled rule needs no valid ref. Gives one clear behavior. | T-010 |
| R-009 | An `[[exceptions]]` entry whose `rule` is `integrity.policy-weakening` MUST be a config error (exit 2), at any level. The rule MUST declare that it does not accept exceptions (DES-0001 R-063). | One exception would hide every future weakening. | T-011 |
| R-010 | If git cannot be started, or the workspace root is not in a git work tree, the result MUST be `error`. | A check that did not run must not pass (G2). | T-012, T-013 |
| R-011 | If `base` does not resolve to a commit, the result MUST be `error`, with a `RuleError.help` (shown as `error-help`, DES-0001 R-034) that explains how to fetch the ref. | Shallow CI clones are common, and the fix must be clear. | T-014 |
| R-012 | If `git ls-tree` prints nothing for `foundry.toml` at the base commit, the result MUST be `passed` with the note "policy introduced; no base version to compare" in `notes`. | Adding a policy is not a weakening. | T-015 |
| R-013 | Any other failure to read the base `foundry.toml` (non-zero exit from `ls-tree` or `cat-file`, or an entry that is not a regular file) MUST give `error`, never `passed`. | Only true absence may pass. A comparison that could not be done must not pass. | T-003, T-016, T-017 |
| R-014 | If the base file cannot be decoded, parsed or validated (including an unknown `schema-version`), the result MUST be `error`. | Without a valid base, Foundry cannot compare. | T-018 |
| R-015 | The rule MUST report a diagnostic for each rule whose effective level (explicit, or the documented default) is lower than at base (W1). | Covers lowered levels and removed entries. | T-019, T-020, T-021 |
| R-016 | The rule MUST report a diagnostic for each `(from, deny-entry)` pair present at base and missing now (W2). | Covers removed boundaries, removed entries and rewritten patterns. | T-022, T-023, T-025, T-031 |
| R-017 | The rule MUST report a diagnostic for each pair that meets the W3 condition in 3.2. | Turning off dev-dependency checks weakens a boundary. | T-024, T-025 |
| R-018 | The rule MUST report a diagnostic for each exception `(rule, path)` present now and missing at base (W4). | New and changed exceptions must be visible (principle 9). | T-026, T-027, T-031 |
| R-019 | The rule MUST report a diagnostic when `schema-version` differs from base (W5). | The meaning of the whole file may change. Forward compatibility only in the MVP. | T-028 |
| R-020 | The rule MUST NOT report changes other than W1 to W5. Changes that leave the parsed policy the same, raise a level, add rules, boundaries or `deny` entries, turn `include-dev` on, remove exceptions, or edit only an exception's reason are not reported. | False alarms train people to ignore the rule. | T-020, T-029, T-030 |
| R-021 | The rule MUST fail when it reports at least one weakening. | A weakening is a violation, not a note. | T-019 |
| R-022 | Each diagnostic's message MUST use the template for its kind in 3.2, and MUST be the same string in human and JSON output. | Clear, identical feedback for people and agents (G3, principle 6). | T-019, T-022 |
| R-023 | Each diagnostic's location MUST be `{file: "foundry.toml", line}`, with `line` set to a 1-based number or `null` exactly as defined in 3.2. | Points to the change, or says honestly that the item is gone. | T-019, T-022 |
| R-024 | Each diagnostic MUST include the help text for its kind in 3.2. | Tells the reader how to fix or approve the change. | T-019 |
| R-025 | When the base config was read, the level used for this rule's result MUST be the stronger of its level at base and its current level. The rule MUST do this by returning its base level in `RuleOutcome.level_override` (DES-0001 R-062). | Lowering this rule from deny to warn must not turn its own finding into a warning. | T-032 |
| R-026 | The rule MUST return its diagnostics in the order defined in 3.2, which the engine keeps (DES-0001 R-058). | Same inputs, same output (principle 3). | T-033 |
| R-027 | `cargo foundry init` MUST write the rule at `deny` with `base = "origin/main"` and the comment from the DES-0001 template, as DES-0001 3.2.1 defines. | New projects get the protection on. DES-0001 owns `init`. | T-034 |
| R-028 | `cargo foundry init` MUST NOT run git to choose `base`. | Matches DES-0001: Foundry does not guess from git state in the MVP. Detection is a DES-0001 open question. | T-034 |
| R-029 | The rule MUST declare the disabled notice `integrity.policy-weakening is disabled: policy changes are not checked`, so that when its level is `allow` the notice is shown under `disabled:` in human output and in `disabled-notes` in JSON (DES-0001 R-064). | Turning the rule off must be visible (G2, principle 9). | T-035 |

### 3.4 Compatibility and migration

- New rule, so there is no existing behavior to break.
- A project that adds `foundry.toml` gets `passed` on that commit (R-012), but only if `base` resolves locally. With no remote, or before the base ref is fetched, the result is `error` (R-011) until the ref exists. `init` always writes `origin/main` (R-027), so a project whose main branch has another name must edit `base`.
- Because of R-007, a config that leaves the rule out must add `base` or set `"allow"`.
- CI must have the base ref. For GitHub Actions, use `actions/checkout` with `fetch-depth: 0`, or run `git fetch origin main` before the check. Otherwise the rule gives `error` (R-011). It fails safely and does not pass.
- Partial clones need git 2.44 or later (R-004).
- When a later schema version is added, its comparison rules need their own design. Until then W5 reports every schema-version change.

### 3.5 Security and risk

**Threat model.** The main actor is a contributor (often an AI agent) who wants a failing check to pass, not a skilled attacker. The rule makes the easy shortcut visible and failing. It does not stop someone who controls the CI setup.

**Limits (principle 11).** Foundry reports weakenings. It does not prevent them. Known gaps:

- **Disabling the rule itself.** Setting the rule to `"allow"` turns it off in the same change, so Foundry cannot report it. R-029 makes it visible in human and JSON output, and CODEOWNERS catches it on review.
- **Changing `base`.** The rule trusts `base` from the current file. Changing it to `"HEAD"` makes the comparison empty, and no weakening is reported. CODEOWNERS is the defense. Section 7 asks about a CI-side base that the change cannot edit.
- **Moving the workspace.** If the workspace directory is moved or renamed (for example `rust/` to `workspace/`), or `--manifest-path` points at a path that did not exist at base, `foundry.toml` is absent at the new path. The result is `passed` with the "introduced" note, even if the same change weakens the policy. CODEOWNERS on `**/foundry.toml` is the defense.
- **Deleting `foundry.toml`.** This rule cannot run without a config. DES-0001 R-007 covers this: `cargo foundry check` without `foundry.toml` is a config error (exit 2), so deleting the file fails loudly.
- **Edits outside `foundry.toml`.** Removing the Foundry step from CI, `#[allow]` attributes, `clippy.toml`, `[lints]` tables, and ignored or deleted tests are not detected. CODEOWNERS on CI files helps with some of these.
- **Stale base.** If the local `origin/main` is old, the comparison is against an old policy. CI should fetch the base ref first.
- **Older git.** On git older than 2.44, Foundry cannot stop lazy fetching, so it refuses to read objects in partial clones (R-004). In full clones no objects are missing, so there is nothing to fetch.

**Failure modes.** Every failure to compare gives `error`, which blocks at `deny` level (R-010, R-011, R-013, R-014). Git cannot wait for input, and does not fetch (R-002 to R-004). `base` cannot be read as a git option (R-007, plus `--end-of-options`). The rule only reads (R-005).

## 4. Alternatives Considered (Required)

### 4.1 Use an existing tool

- **Description:** Use what already exists instead of a Foundry rule:
  - CODEOWNERS and branch protection (GitHub, GitLab) only.
  - A plain CI script: `git diff --exit-code origin/main -- foundry.toml`.
  - A general policy engine such as Conftest (Open Policy Agent), with hand-written Rego rules that compare two TOML files.
  - Danger (danger-js / danger-rs) to post a pull request comment when the file changes.
  - cargo-deny, which checks dependencies against `deny.toml`.
- **Pros:** No new code. CODEOWNERS already handles who may approve.
- **Cons:**
  - CODEOWNERS works only on the code host, after a push. An agent running checks locally gets no signal. It treats a stricter change the same as a weaker one, and says nothing about what was weakened.
  - A plain `git diff` script fails on every change, including stricter changes and formatting. It knows nothing about defaults, and its messages do not explain the problem.
  - Conftest needs a second tool and Rego. Each project would have to rewrite Foundry's levels, defaults and boundary pairs and keep them in sync.
  - Danger needs code-host API tokens and network access (principle 3), and a comment is not a failing check.
  - cargo-deny has no feature for comparing its own config across git refs.
- **Why rejected:** None of these gives a deterministic, local check that understands levels, defaults and boundaries, and explains each weakening. We do use CODEOWNERS, as the approval step (3.2). This rule adds detection, so the two work together.

### 4.2 Run the checks with the policy from the base branch

- **Description:** In CI, load `foundry.toml` from the base ref instead of the working tree, so a pull request cannot change the rules it is checked against.
- **Pros:** It closes the "disable the rule" and "change `base`" gaps completely.
- **Cons:** A pull request that makes the policy stricter, or adds a boundary for a new crate, is not checked against its own new rules until it is merged. The base ref must come from outside the config, which means a new CLI flag. Local and CI runs would behave differently (G2).
- **Why rejected:** Not for the MVP. A CI-side base override is kept as an open question (section 7).

### 4.3 Approval records inside `foundry.toml`

- **Description:** Add a `[[policy-changes]]` table with a reason and an approver. The rule passes when every weakening has a matching record.
- **Pros:** The pull request turns green without a manual merge override.
- **Cons:** Anyone, including an agent, can type an approver's name. Foundry cannot check it without the code host's API (network). The records pile up in the file.
- **Why rejected:** It would give approval that looks trusted but is not checked (principle 11). Code review already provides real, authenticated approval.

### 4.4 Check approvals through the code host API

- **Description:** Foundry asks GitHub or GitLab whether a code owner approved the pull request.
- **Pros:** Real, authenticated approval, and the check turns green on its own.
- **Cons:** It needs network access and tokens, ties Foundry to one vendor, and gives different results locally and in CI.
- **Why rejected:** It breaks principles 3 and 5.

### 4.5 Compare with the merge-base instead of the tip of `base`

- **Description:** Compare with `git merge-base HEAD <base>`, so only the branch's own changes count.
- **Pros:** No false reports when the branch is behind a base that has since become stricter.
- **Cons:** It differs from the spec ("the version at git ref base"). It needs more history in shallow clones. A merge can still drop stricter base changes when there are conflicts.
- **Why rejected:** Comparing with the tip fails safely: a branch behind a stricter base gets a report, and rebasing fixes it. In GitHub pull request builds the checked-out commit is a merge with the latest base anyway. Kept as an open question.

### 4.6 Fail on any change to `foundry.toml`

- **Description:** Treat every edit as needing approval.
- **Pros:** Very simple. No comparison rules to maintain.
- **Cons:** It blocks stricter changes, which Foundry wants to encourage, and formatting changes. It teaches people to ignore the rule.
- **Why rejected:** Too many false alarms (R-020).

### 4.7 Do nothing

- **Description:** Rely on reviewers to notice changes to `foundry.toml`.
- **Why rejected:** This is the problem itself. A weakening in a large diff passes quietly, and the agent gets a green check. It fails G1 and principle 8.

## 5. Testing (Required)

Most tests run end to end: they create a temporary git repository with a Cargo workspace, commit a base `foundry.toml`, edit the working tree, and run `cargo foundry check --format json` (with `tool.*` rules set to `allow` unless noted). "Fails" means the `integrity.policy-weakening` result is `failed`. Exit codes follow DES-0001.

Tests marked **(lib)** are unit tests in `foundry-core`. They call the comparison function directly with an injected rule registry (rule IDs and default levels) and an injected set of supported schema versions. They cover branches that the MVP binary cannot reach (3.2, "Forward compatibility"). No special build of the binary is used.

Tests that need it put a **git shim** first on `PATH`: a script that appends its argv and the values of `GIT_TERMINAL_PROMPT` and `GIT_NO_LAZY_FETCH` to a log file, then runs the real git. It can also be told to print a fake `git version`.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | Unchanged policy | Given base `main` with a policy, when the working tree has the same file and `base = "main"` | `passed`, exit 0 | R-001 |
| T-002 | Workspace in a subfolder | Given the workspace at `rust/` in the repo, policy at `rust/foundry.toml`, `tool.fmt` lowered | Fails with a diagnostic for `tool.fmt` | R-001 |
| T-003 | No network, no prompts | Given git 2.44 or later, a partial clone (`--filter=blob:none`) whose base blob is missing, an unreachable remote, and the git shim; run with stdin closed and a 30 s hard timeout | `error`, exit 1, within the timeout. The shim log shows both variables set on every call and no `fetch`, `pull`, `push`, `ls-remote`, `remote`, `clone` or `submodule` call | R-002, R-003, R-013 |
| T-004 | Old git in a partial clone | Given the shim reporting `git version 2.39.0`, (a) in a partial clone and (b) in a full clone | (a) `error`, exit 1, `error-help` mentions upgrading git, no `ls-tree` or `cat-file` in the log. (b) `passed` | R-004 |
| T-005 | Read-only | Given a weakened working tree with staged and unstaged changes | `git status --porcelain`, the index, refs and stash list are the same before and after | R-005 |
| T-006 | Uncommitted edit | Given a committed policy equal to base, when `tool.test` is lowered in the working tree only | Fails with a diagnostic for `tool.test` | R-006 |
| T-007 | Missing `base` | Given `"integrity.policy-weakening" = "deny"` | Config error, exit 2 | R-007 |
| T-008 | Rule left out of `[rules]` | Given a config without the rule | Config error, exit 2; message says to add `base` or set `"allow"` | R-007 |
| T-009 | Bad `base` | Given `base = "--output=/tmp/x"`, and separately `base = ""` | Config error, exit 2, for both; no file `/tmp/x` created | R-007 |
| T-010 | Disabled rule with no valid `base` | Given `"integrity.policy-weakening" = "allow"`, and separately `{ level = "allow", base = "" }` | Config valid; the rule does not run; exit 0 | R-008 |
| T-011 | Exception on this rule | Given `[[exceptions]] rule = "integrity.policy-weakening"` | Config error, exit 2 | R-009 |
| T-012 | git missing | Given `PATH` without git | `error`, exit 1, `error-help` mentions installing git | R-010 |
| T-013 | Not a git repo | Given a workspace outside any git work tree | `error`, exit 1 | R-010 |
| T-014 | Missing ref | Given `base = "origin/main"` in a clone without that ref | `error`, exit 1, `error-help` mentions `git fetch` / `fetch-depth: 0` | R-011 |
| T-015 | Policy introduced | Given a base commit without `foundry.toml`, and a new file in the working tree | `passed`, exit 0; the result's `notes` equals `["policy introduced; no base version to compare"]`; human output has a matching `note:` line | R-012 |
| T-016 | Missing base object | Given a full clone where the loose object for the base `foundry.toml` blob is deleted | `error`, exit 1, not `passed` | R-013 |
| T-017 | Not a regular file at base | Given base where `foundry.toml` is (a) a symlink and (b) a directory | `error`, exit 1, for each | R-013 |
| T-018 | Broken base file | Given base files that are (a) invalid TOML, (b) using an unknown key, (c) `schema-version = 99` | `error`, exit 1, for each | R-014 |
| T-019 | Level lowered | Given base `"tool.clippy" = "deny"` on line 6, when changed to `"warn"` | Fails, exit 1; one diagnostic with message `rule "tool.clippy" lowered from deny to warn`, location `{file: "foundry.toml", line: 6}`, and the W1 help text; human output shows the same message and help | R-015, R-021, R-022, R-023, R-024 |
| T-020 | Default-deny entry removed | Given base `"tool.fmt" = "deny"`, when the entry is removed | `passed`, no diagnostics | R-015, R-020 |
| T-021 | (lib) Entry removed, weaker default | Given a registry with a rule whose default is `warn`, set to `deny` at base and removed now | One W1 diagnostic `deny` to `warn`, with `line: null` | R-015 |
| T-022 | Boundary removed | Given base boundary `from = "core", deny = ["infra"]`, when the boundary is deleted | Fails; diagnostic `boundary "core" no longer denies "infra"`, location `{file: "foundry.toml", line: null}` | R-016, R-022, R-023 |
| T-023 | Deny entry removed or rewritten | Given base `deny = ["infra", "api-*"]`, when changed to `deny = ["infra", "api-v1"]` | Fails; one diagnostic for `api-*`; none for `infra` | R-016 |
| T-024 | include-dev turned off | Given base `include-dev = true`, when set to `false`, and separately when the key is removed | Fails, one W3 diagnostic each, with the boundary's header line | R-017 |
| T-025 | Boundary with include-dev removed | Given base boundary with `include-dev = true`, when the boundary is deleted | Fails with exactly one diagnostic per pair, all W2; no W3 | R-016, R-017 |
| T-026 | New exception | Given no exceptions at base, when one is added with a reason | Fails; diagnostic names rule, path and reason, with the `[[exceptions]]` header line | R-018 |
| T-027 | Widened exception | Given base exception path `crates/legacy/**`, when changed to `crates/**` | Fails; diagnostic for `(rule, "crates/**")` | R-018 |
| T-028 | (lib) Schema version changed | Given supported versions {1, 2}, base version 1 and current version 2 | One W5 diagnostic showing `1` and `2` | R-019 |
| T-029 | Stricter changes only | When a level is raised, a boundary and a deny entry are added, `include-dev` is turned on, and an exception is removed | `passed`, exit 0, no diagnostics | R-020 |
| T-030 | Neutral changes only | When keys are reordered, comments and blank lines changed, `"deny"` rewritten as `{ level = "deny" }`, and an exception's reason edited | `passed`, exit 0, no diagnostics | R-020 |
| T-031 | Text-only pattern comparison | When (a) `from = "core"` becomes `from = "*"`, and (b) an exception path `crates/**` becomes `crates/legacy/**` | Fails: (a) one W2 diagnostic for `("core", ...)`; (b) one W4 diagnostic for `crates/legacy/**` | R-016, R-018 |
| T-032 | Rule lowers itself | Given base rule at `deny`, when the current file sets it to `{ level = "warn", base = "origin/main" }` | Result is `failed`, and the result and its diagnostics have level `deny`, exit 1 | R-025 |
| T-033 | Stable order | Given a change with W1 (two rules), W2, W3 and W4 weakenings, run twice | Order: W1 by rule ID, W2/W3 by `(from, entry)`, W4; byte-identical JSON both times | R-026 |
| T-034 | init writes the rule | With the git shim on `PATH`: (a) in a clone that has `origin/main` and whose `origin/HEAD` points to `origin/trunk`, where base has no `foundry.toml`: run `init`, then `check`. (b) In a repo with no remote: run `init`, then `check` | (a) File has `base = "origin/main"` and the DES-0001 comment; `init` prints nothing about `base`; the shim log has no git call from `init`; `check` gives `passed` with the "introduced" note, exit 0. (b) File has `base = "origin/main"`; `check` gives `error` with fetch help in `error-help`, exit 1 | R-027, R-028 |
| T-035 | Rule disabled notice | Given the rule set to `"allow"` | Human output has `note: integrity.policy-weakening is disabled: policy changes are not checked` under the `disabled:` line. JSON `disabled-notes` contains the same text | R-029 |

## 6. FAQ

**Q: Why not just block every change to `foundry.toml`?**

A: Stricter changes are good and should be easy. Blocking them would teach people to ignore the rule (see 4.6).

**Q: My pull request only touches code, but the rule says a boundary was removed.**

A: Your branch is probably behind `base`, and `base` added that boundary after you branched. Rebase on the base branch, or merge it in. See 4.5.

**Q: I made a pattern narrower, but the rule still reports it.**

A: Patterns and paths are compared as text, so any rewrite of a boundary pattern or exception path is reported (3.2). Add the new item in one pull request and remove the old one in a second, or land it as a reviewed weakening.

**Q: The rule gives `error` in GitHub Actions.**

A: `actions/checkout` makes a shallow, single-branch clone by default. Use `fetch-depth: 0`, or run `git fetch origin main` before `cargo foundry check`.

**Q: How do I land an intentional weakening?**

A: See 3.2, "Approving an intentional weakening".

**Q: Can I use `base = "HEAD"` locally?**

A: Yes. It checks your uncommitted edits against your last commit. In CI it would compare a commit with itself, so use the base branch there.

**Q: Does this catch `#[allow(clippy::...)]` or an `#[ignore]`d test?**

A: No. It covers only `foundry.toml`. See 3.5, Limits.

**Q: Why is a change to the reason of an exception not reported?**

A: It does not change what is excepted. The reason text is still shown in every excepted diagnostic and in code review.

## 7. Open Questions

- Should CI be able to set the base ref from outside the config (for example a `--policy-base` flag or an environment variable), so a change cannot edit or disable its own integrity check? — maintainers
- Is the manual merge override for approved weakenings too heavy in practice? Should a later design add an offline approval mechanism? — maintainers, after first real use
- Should the comparison use the merge-base instead of the tip of `base`? — maintainers
- Should a missing `foundry.toml` at base, when a `foundry.toml` exists elsewhere in the base tree, give `error` instead of `passed`, to close the "moving the workspace" gap? This would block adding new workspaces in monorepos. — maintainers
- Should `init` detect the default branch instead of writing `origin/main`? This is the DES-0001 open question on `init`; this design follows its answer. — maintainers
- Should a later design detect weakening in `clippy.toml`, `rustfmt.toml`, `[lints]` tables and CI workflow files? — maintainers

## 8. Decision (Required)

- **Outcome:**
- **Date:**
- **Decided by:**
- **Rationale:**
- **Conditions / follow-ups:**
