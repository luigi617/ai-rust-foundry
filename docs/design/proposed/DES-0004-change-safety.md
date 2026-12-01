# DES-0004: Change safety: API, dependencies and regressions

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

[DES-0001](../accepted/DES-0001-cli-config-and-check-model.md) defines the config file,
rule levels, statuses, exceptions and output. It defines no rule. This design adds three
rules for changes that break promises to users or bring in unsafe code from outside.

The [research](../../research/ai-repo-problems.md) (group C) found:

| Problem | Evidence | What a repository check can do |
|---|---|---|
| C1 Regressions and follow-up fixes | Measured: agent merges are followed by fixes at 1.62× the odds; 45.1% of merged Claude Code PRs needed more changes. | Catch broken public APIs. Behavior is the job of tests. |
| C2 Security weaknesses | Measured, mostly older models and other languages. More vulnerable dependencies in agent-heavy repos (Xia & Miller). | Run existing advisory checks on dependencies. |
| C3 Hallucinated APIs and packages | Measured: 5.2–21.7% of suggested packages do not exist; 43% of fake names come back on every rerun, so attackers can register them. Rust crates: abstract only. | Show every new crate to the reviewer. |
| C4 Destructive actions | Repeated. | Nothing: this is agent permissions, not repository policy. |

Facts:

- A crate or method that does not exist fails `cargo build`. The risk that is left is a
  name that exists but is the wrong or a malicious crate.
- [cargo-semver-checks](https://github.com/obi1kenobi/cargo-semver-checks) compares a
  crate's public API with a baseline git revision and knows semver: a breaking change
  passes when the major version was raised.
- [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) checks advisories, licenses,
  banned crates and sources, with its own `deny.toml`. Its ignore entries take a reason.
- `Cargo.lock` lists every resolved package with its name, version and source.

**Evidence gaps.** No source shows agents breaking public Rust APIs specifically; the case
rests on C1 in general and on library maintainers (charter section 8). No Rust field data
on slopsquatting was found.

## 2. Problem Definition (Required)

- **Broken promises go unnoticed.** An agent can remove or change a public item while
  tests still pass. The break shows up only when users upgrade.
- **New crates slip through.** A new line in `Cargo.toml` and a long `Cargo.lock` diff
  are easy to miss in review. A hallucinated name that an attacker registered builds fine.
- **Dependency checks sit outside the policy.** Projects that run cargo-semver-checks or
  cargo-deny call them from CI scripts. A missing tool or a dropped step can look like a
  pass (charter G2).

### 2.1 Goals (Required)

- Run cargo-semver-checks and cargo-deny through `cargo foundry check`, with results in
  DES-0001 form.
- Show every crate a change adds, so a person checks it.
- Never pass when a tool or the base revision is missing.

### 2.2 Non-goals

- Finding behavior regressions. Tests do this; protecting tests is DES-0003.
- Declared behavior contracts. No evidence yet that a new format helps; revisit later.
- Code security scanning. Clippy and DES-0006 cover what Rust tools can check today.
- Looking up crates on crates.io (age, downloads, owner). Needs the network and results
  change over time (principle 3). See Open Questions.
- Sandboxing or limiting agent actions (C4). Not a repository check.
- Checking that `Cargo.lock` matches the manifests. `cargo build --locked` does this.

## 3. Solution (Required)

### 3.1 Overview

| Rule | What it does | Default level |
|---|---|---|
| `compat.public-api` | Runs cargo-semver-checks against the base revision. | `allow` |
| `deps.deny` | Runs `cargo deny check`. | `allow` |
| `deps.new-crate` | Lists crates in `Cargo.lock` that are not in the base `Cargo.lock`. | `warn` |

### 3.2 Detailed design (Required)

#### Base revision

- `compat.public-api` and `deps.new-crate` take a parameter `base` (string, default
  `origin/main`).
- The rule compares the working tree with `git merge-base <base> HEAD`, so changes made on
  the base branch since the branch point are not counted.
- If `base` does not resolve, or there is no merge base (for example a shallow clone), the
  result is `error`. Help: "fetch the base branch (`git fetch origin main`, or
  `fetch-depth: 0` in CI) or set `base`."
- Rules never check out or change files; they read the base with `git show` or let the
  tool do it.

#### `compat.public-api`

1. Probe: `cargo semver-checks --version`. On failure, `error` with help
   "`cargo install cargo-semver-checks --locked`".
2. Run in the workspace root: `cargo semver-checks --workspace --baseline-rev <merge-base>`.
3. Exit 0: `passed`. Non-zero with failed lints in the output: `failed`, one problem per
   failed lint per crate. Anything else: `error` with the output tail as reason.

Each problem has the lint as message (`` `function_missing`: pub fn removed or renamed ``),
the crate's `Cargo.toml` as location (so an exception covers one crate), the tool's text
for that lint as output, and help "restore the item, or raise the major version if the
break is on purpose". cargo-semver-checks skips crates with `publish = false`.

#### `deps.deny`

1. Probe: `cargo deny --version`. On failure, `error` with help
   "`cargo install cargo-deny --locked`".
2. Run in the workspace root: `cargo deny --format json check`. Foundry does not change how
   cargo-deny finds its config.
3. Each error-level diagnostic becomes one problem: message, help from its notes, no
   location. Warning-level diagnostics become notes.
4. Exit 0: `passed`. Non-zero with at least one error diagnostic: `failed`. Anything else,
   including JSON that cannot be read: `error`.

Exceptions for this rule live in `deny.toml` (`ignore` and `skip` entries with a reason),
not in `foundry.toml`. Problems have no file, so DES-0001 exceptions cannot apply
(DES-0001 R-018).

#### `deps.new-crate`

- Reads `Cargo.lock` from the working tree and from the merge base (`git show`).
- Only packages with a `source` (registry or git) count. Workspace and path crates do not.
- A package is new when no package with the same name and source exists in the base file.
  A version change is not new.
- One problem per new package, sorted by name, then source:
  - message: `` new crate `foo 1.2.3` from crates.io ``;
  - location: `Cargo.lock`, line of its `[[package]]` entry;
  - help: "check the name is spelled right and the crate is the one you meant: owner,
    repository and downloads on crates.io. Remove it if it is not needed."
- `Cargo.lock` missing in the working tree or the base: `error`.
- The default `warn` makes this a review signal. Approval is the normal PR review: once
  merged, the crate is in the base. Projects that need a hard gate use cargo-deny
  `[bans] allow` through `deps.deny`, or cargo-vet.

#### Example

```toml
schema-version = 1

[rules]
"compat.public-api" = { level = "deny", base = "origin/release" }
"deps.deny" = "deny"
"deps.new-crate" = "warn"
```

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | `compat.public-api` and `deps.new-crate` MUST compare the working tree with `git merge-base <base> HEAD`. | Only this change is checked. | T-001 |
| R-002 | When `base` does not resolve or has no merge base, the rule MUST be `error` with help that names `base` and how to fetch it. | A missing base never passes. | T-002 |
| R-003 | Rules MUST NOT change the working tree, the index or git refs. | A check only reads. | T-003 |
| R-004 | When the tool's `--version` probe fails, `compat.public-api` and `deps.deny` MUST be `error` with an install command as help. | A missing tool never passes. | T-004 |
| R-005 | `compat.public-api` MUST run `cargo semver-checks --workspace --baseline-rev <merge-base>` in the workspace root. | Same command everywhere. | T-005 |
| R-006 | `compat.public-api` MUST report one problem per failed lint per crate, located at that crate's `Cargo.toml`. | One fix per problem; exceptions per crate. | T-006 |
| R-007 | `deps.deny` MUST run `cargo deny --format json check` in the workspace root and MUST report one problem per error-level diagnostic. | Uses the project's own `deny.toml`. | T-007 |
| R-008 | `deps.deny` SHOULD turn warning-level diagnostics into notes. | Shown without failing. May drop them if there are many. | T-007 |
| R-009 | `compat.public-api` and `deps.deny` MUST be `passed` only on exit 0, and MUST be `error` on a non-zero exit without readable failures. | When unsure, error. | T-008 |
| R-010 | `deps.new-crate` MUST report one problem per package with a source whose name and source are not in the base `Cargo.lock`, located at its `[[package]]` line. | Every new crate gets a look. | T-009 |
| R-011 | `deps.new-crate` MUST NOT report version changes or packages without a source. | Only new code from outside. | T-010 |
| R-012 | `deps.new-crate` MUST be `error` when `Cargo.lock` is missing in the working tree or the base. | No lock, no answer. | T-011 |
| R-013 | Default levels MUST be `allow` for `compat.public-api` and `deps.deny`, and `warn` for `deps.new-crate`. | See 3.4. | T-012 |
| R-014 | `explain` for each rule MUST state in `limits` that it does not check behavior, and for `deps.new-crate` that it does not judge whether a crate is safe. | No false promises. | T-013 |

### 3.4 Compatibility and migration

- New rules; no config changes.
- **Deviation from DES-0001.** DES-0001 says new rules default to `deny`. Here they do not:
  - `compat.public-api` and `deps.deny` need tools that are not installed by default, and
    many projects publish no library. At `deny` every zero-config run would fail.
  - `deps.new-crate` flags normal, wanted changes; it is a signal, not a violation.

### 3.5 Security and risk

| Risk | Mitigation |
|---|---|
| A pass is taken as "the change is safe". | `explain` limits (R-014); docs say behavior is not checked. |
| A malicious crate is approved by a quick review. | Help text says what to check; cargo-vet or `[bans] allow` for a hard gate. |
| Advisory results change as the database grows. | On purpose: new advisories must show. A failed fetch is `error`. |
| Parsing cargo-semver-checks text breaks on a new release. | Unreadable output is `error` (R-009); Open Question 3. |
| An agent weakens `deny.toml` or a level. | Shown in review; gate changes are DES-0003's scope. |
| The tools build project code. | Same trust as running them directly (DES-0001 3.5). |

## 4. Alternatives Considered (Required)

### 4.1 Do nothing: run the tools from CI

- **Description:** Use `cargo-semver-checks-action` and `cargo-deny-action` directly.
- **Pros:** No new code.
- **Cons:** A dropped step or missing tool leaves no trace; no shared output; nothing lists
  new crates.
- **Why rejected:** Leaves the Section 2 problems.

### 4.2 Public API snapshot file (`cargo-public-api`)

- **Description:** Commit a text file of the public API; fail when it differs.
- **Pros:** No base revision; the API change shows in the diff.
- **Cons:** Needs nightly; every addition needs a file update; does not know semver.
- **Why rejected:** More work per change for the MVP. May come back as a later rule.

### 4.3 Look up new crates on crates.io

- **Description:** Flag new crates that are very new, have few downloads or no repository.
- **Pros:** Targets slopsquatting directly.
- **Cons:** Needs the network; results change day to day; rate limits.
- **Why rejected:** Breaks principle 3 for a required check. Open Question 4.

### 4.4 Require audits (`cargo-vet`) or an allowlist in `foundry.toml`

- **Description:** Every new crate needs a recorded audit, or must be on an approved list.
- **Pros:** A hard supply-chain gate.
- **Cons:** cargo-vet is heavy to set up; an allowlist copies cargo-deny `[bans] allow`
  and needs new config keys.
- **Why rejected:** Too heavy as a default. Projects can use either next to
  `deps.new-crate`.

## 5. Testing (Required)

Tests use a temporary git repository with a Cargo workspace, a base branch and a change
branch. Fake `cargo-semver-checks` and `cargo-deny` binaries on `PATH` print fixed output
and exit codes.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | Merge base | Base branch adds crate A after the branch point; change adds crate B. | Only B reported; fake semver-checks gets the merge-base commit. | R-001 |
| T-002 | Bad base | `base = "origin/nope"`; then a shallow clone. | `error`, help names `base` and fetching. | R-002 |
| T-003 | Read only | Run all rules with uncommitted edits. | `git status`, index and refs unchanged. | R-003 |
| T-004 | Tool missing | Remove fake tools from `PATH`; set both rules to `deny`. | Both `error` with install help; exit 1. | R-004 |
| T-005 | Command | Log the fake tool's arguments and working directory. | Exact command, run in the root. | R-005 |
| T-006 | API break | Fake semver-checks reports two lints in crate `a`, one in `b`. | Three problems at `crates/a/Cargo.toml` and `crates/b/Cargo.toml`; an exception for `crates/a/**` covers two. | R-006 |
| T-007 | cargo-deny results | Fake output: two errors, one warning; then none, exit 0. | Two problems and one note, `failed`; then `passed`. | R-007, R-008 |
| T-008 | Unreadable failure | Each fake tool exits 1 with unknown text or bad JSON. | `error` with a reason, never `passed` or `failed`. | R-009 |
| T-009 | New crate | Change adds `foo` (registry) and `bar` (git). | Two problems, sorted, at their `[[package]]` lines. | R-010 |
| T-010 | Not new | Change bumps `serde` and adds a workspace crate. | No problems; `passed`. | R-011 |
| T-011 | No lock | Delete `Cargo.lock`; then a base without one. | `error` both times. | R-012 |
| T-012 | Defaults | No `foundry.toml`. | `deps.new-crate` runs at `warn`; the other two are disabled. | R-013 |
| T-013 | Explain | `explain` each rule, JSON. | `limits` has the required statements. | R-014 |

## 6. Open Questions

1. DES-0003 also needs a base revision. Both should share one setting, for example a
   top-level `base` key or `check --base REV`. Either is a DES-0001 amendment, since unknown
   keys and flags are errors today. — maintainers
2. Should a rule be able to return `not-run` when its tool is missing? DES-0001 lets only
   the engine skip rules. This would let tool rules default to `deny` without failing
   zero-config runs. — maintainers
3. Which cargo-semver-checks versions are supported while Foundry parses its text output?
   Switch to machine-readable output when the tool has it. — maintainers
4. Should `deps.new-crate` add a note with crates.io data (age, downloads), off by default,
   given it needs the network? — maintainers

## 7. Decision (Required)

- **Outcome:**
- **Date:**
- **Decided by:**
- **Rationale:**
- **Conditions / follow-ups:**
