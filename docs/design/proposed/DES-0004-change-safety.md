# DES-0004: Change safety: public API and dependencies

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
rules for changes that break promises to users or bring in code from outside.

Studies and reports on AI-written code show:

| Problem | Evidence | What a repository check can do |
|---|---|---|
| Regressions and follow-up fixes | Measured: merged agent PRs need a follow-up fix 1.62× as often as human PRs ([Takerngsaksiri](https://arxiv.org/abs/2609.26847)); 45.1% of merged Claude Code PRs needed more changes ([Watanabe](https://arxiv.org/abs/2509.14745)). One study finds the gap mostly goes away when adjusted for change size ([abstract only](https://arxiv.org/abs/2601.20109)). These are behavior regressions, so they support this design only indirectly. | Catch broken public APIs. Behavior is the job of tests. |
| Security weaknesses | Measured, but mostly on older models and other languages. 182 repos: more corrective maintenance and more vulnerable dependencies, tied to the rate of unreviewed changes ([Xia & Miller](https://arxiv.org/abs/2607.09902)). | Run existing advisory checks on dependencies. |
| Made-up APIs and packages | Measured: 5.2–21.7% of suggested packages do not exist; 43% of made-up names come back on every rerun, so attackers can register them ([Spracklen](https://arxiv.org/abs/2406.10279)). For Rust crates, only a [paper abstract](https://arxiv.org/abs/2606.08444) (no numbers). | Show every new direct dependency to the reviewer. |
| Destructive actions | Many reports ([gemini-cli #15821](https://github.com/google-gemini/gemini-cli/issues/15821)), no measurements. | Nothing: this is agent permissions, not repository policy. |

A crate or method that does not exist fails `cargo build`. What is left: a real crate
name that is the wrong crate, or a malicious one.
[cargo-semver-checks](https://github.com/obi1kenobi/cargo-semver-checks) compares a crate's
public API with a git revision and knows semver; it skips `publish = false` crates.
[cargo-deny](https://github.com/EmbarkStudios/cargo-deny) checks advisories, licenses, bans
and sources, with its own `deny.toml`.

**Evidence gaps.** No source shows agents breaking public Rust APIs; the case rests on
follow-up fixes in general and on library maintainers, who must keep their API promises.
No Rust field data was found on attackers registering crate names that AI makes up.

## 2. Problem Definition (Required)

- **Broken promises go unnoticed.** An agent can remove or change a public item while
  tests still pass. The break shows up only when users upgrade.
- **New crates slip through.** A new line in `Cargo.toml` is easy to miss in a long
  `Cargo.lock` diff. A made-up name that an attacker registered builds fine.
- **Dependency checks sit outside the policy.** Projects call these tools from CI scripts.
  A missing tool or a dropped step can look like a pass.

### 2.1 Goals (Required)

- Run cargo-semver-checks and cargo-deny through `cargo foundry check`, with results in
  DES-0001 form.
- Show every direct dependency a change adds, so a person checks it.
- Never pass when a tool, a crate's check or the base revision is missing.

### 2.2 Non-goals

- Finding behavior regressions. Tests do this; protecting tests is a separate design
  ([DES-0003](DES-0003-check-integrity.md), proposed).
- A file that lists promised behavior. No evidence yet that it helps; revisit later.
- Code security scanning. Not covered by any current design; Clippy covers a little.
- `unsafe` in dependencies. cargo-geiger has no stable output; later.
- Looking up crates on crates.io. See Section 4.
- Sandboxing or limiting agent actions. Not a repository check.
- Layering between workspace crates: `arch.crate-deps`
  ([DES-0002](DES-0002-architecture-boundaries.md), proposed). Workspace-wide crate bans
  belong in cargo-deny `[bans]`, run by `deps.deny`.

## 3. Solution (Required)

### 3.1 Overview

| Rule | What it does | Default level |
|---|---|---|
| `compat.public-api` | Runs cargo-semver-checks for each library crate against the base. | `allow` |
| `deps.deny` | Runs `cargo deny check`. | `allow` |
| `deps.new-crate` | Lists direct dependencies not in the base `Cargo.lock`. | `allow` |

### 3.2 Detailed design (Required)

#### Base revision

- `compat.public-api` and `deps.new-crate` compare with `git merge-base REV HEAD`, where
  `REV` comes from `check --base REV` (Open Question 1). Later base-branch changes do not
  count.
- No `--base`: `not-run` (Open Question 2). Not a git repository, `REV` does not resolve,
  or no merge base (for example a shallow clone): `error` with help "fetch the base branch
  (`git fetch origin main`, or `fetch-depth: 0` in CI)".

#### Tools and the lock file

- Check the tool is installed: `cargo semver-checks --version` or `cargo deny --version`.
  If this fails, or the version is below the minimum Foundry supports, `error` with help
  "`cargo install cargo-semver-checks --locked`" (or `cargo-deny`).
- Then run `cargo metadata --locked --format-version 1` through `$CARGO` (DES-0001 R-002).
  If it fails, `error` with help "update `Cargo.lock` (`cargo update -w`) and commit it".
  cargo-deny also gets `--locked`, so no tool rewrites `Cargo.lock`.

#### `compat.public-api`

1. Crates to check: workspace members with a `lib` or `proc-macro` target and `publish`
   not `false`. None: `error` with help "no library crate to check; set the rule to
   `allow`".
2. A crate whose `Cargo.toml` is not at the merge base is new: a note, not checked.
3. For each other crate, in the workspace root:
   `cargo semver-checks --package <name> --baseline-rev <merge-base>`. This builds rustdoc
   JSON twice per crate, which can take minutes on a large workspace.
4. Exit 0: no problems. Non-zero with failed lints: one problem per lint. Anything else,
   for any crate: the rule is `error`; the reason names the crate and shows the last lines
   of output.

Each problem has:

- message: `` `function_missing`: pub fn removed or renamed ``;
- location: the crate's `Cargo.toml`, so an exception covers one crate;
- output: the tool's text for that lint;
- help: "restore the item, or raise the major version (minor for 0.x) if the break is on
  purpose".

#### `deps.deny`

1. No `deny.toml`, `.deny.toml` or `.cargo/deny.toml` in the workspace root: `error` with
   help "`cargo deny init`". Built-in defaults allow no license, so most crates would fail.
2. Run in the workspace root: `cargo deny --locked --format json check`. All checks run;
   `deny.toml` decides what each allows. Diagnostics are read as JSON lines from stderr.
3. Each error diagnostic becomes one problem: message, help from its notes, no file. Each
   warning becomes a note. With no file, Foundry exceptions cannot apply (DES-0001
   R-018); use `ignore` and `skip` in `deny.toml`, each with a reason.
4. Exit 0: no problems. Non-zero with at least one error diagnostic: `failed`. Anything
   else, including JSON that cannot be read: `error`.

#### `deps.new-crate`

- Reads `Cargo.lock` from the working tree and from the merge base (`git show`).
- Local packages have no `source`; all others are external. An external package is
  direct when a local package lists it in its `dependencies`.
- Registry sources are compared as written. Git sources are compared by URL only, without
  `?rev=`, `?branch=`, `?tag=` and `#<sha>`.
- A package is new when no package with the same name and source is in the base file. A
  version or commit change is not new.
- One problem per new direct package, sorted by name, then source:
  - message: `` new crate `foo 1.2.3` from crates.io `` (or `` from git <url> ``);
  - location: the `Cargo.toml` of the first local package, by path, that depends on it;
  - help: "check the name is spelled right and it is the crate you meant: owner,
    repository and downloads on crates.io. Remove it if it is not needed."
- New transitive packages: one note with their count and names.
- `Cargo.lock` missing in the working tree or the base: `error`, help "commit `Cargo.lock`".

Example: `"deps.new-crate" = "warn"` in `[rules]`, then `cargo foundry check --base
origin/main`. At `warn` this is a review signal.

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | `compat.public-api` and `deps.new-crate` MUST compare with `git merge-base REV HEAD`. | Only this change is checked. | T-001 |
| R-002 | Without `--base`, these rules MUST be `not-run`. Not a git repository, an unknown `REV` or no merge base MUST give `error` with help on fetching. | A missing base never passes. | T-002 |
| R-003 | Rules MUST NOT change tracked files, the index or git refs. Output under `target/` is allowed. | A check only reads. | T-003 |
| R-004 | When `--version` fails or is below the minimum supported version, `compat.public-api` and `deps.deny` MUST be `error` with an install command as help. | A missing or unknown tool never passes. | T-004 |
| R-005 | `compat.public-api` and `deps.deny` MUST be `error` when `cargo metadata --locked` fails, and MUST pass `--locked` to cargo-deny. | Tools do not rewrite `Cargo.lock`. | T-003 |
| R-006 | `compat.public-api` MUST run, via `$CARGO`, `cargo semver-checks --package <name> --baseline-rev <merge-base>` for each publishable library crate that exists at the merge base. | One clear result per crate. | T-005 |
| R-007 | `compat.public-api` MUST report one problem per failed lint, located at that crate's `Cargo.toml`. | One fix per problem; exceptions per crate. | T-006 |
| R-008 | `compat.public-api` MUST be `error` when any crate could not be checked, or there is no library crate. New crates MUST get a note. | An unchecked crate never passes. | T-007 |
| R-009 | `deps.deny` MUST be `error` without a `deny.toml`. | Built-in defaults flood the report. | T-008 |
| R-010 | `deps.deny` MUST run `cargo deny --locked --format json check` in the workspace root and report one problem per error diagnostic. | Uses the project's own `deny.toml`. | T-008 |
| R-011 | `deps.deny` SHOULD turn warning diagnostics into notes. | Warnings are shown but do not fail the check. | T-008 |
| R-012 | Both tool rules MUST be `error` on a non-zero exit without readable failures. | When unsure, error. | T-009 |
| R-013 | `deps.new-crate` MUST report one problem per new direct external package, and list new transitive packages in one note. | Every crate a person chose gets a look, without noise. | T-010 |
| R-014 | `deps.new-crate` MUST NOT report version changes, git commit changes or local packages. | Only new code from outside. | T-011 |
| R-015 | `deps.new-crate` MUST be `error` when `Cargo.lock` is missing in the working tree or the base. | No lock, no answer. | T-012 |
| R-016 | All three rules MUST default to `allow`. | See 3.4. | T-013 |
| R-017 | `explain` MUST state in `limits` that no rule checks behavior, and that `deps.new-crate` does not judge whether a crate is safe. | No false promises. | T-014 |

### 3.4 Compatibility and migration

- New rules. `check --base` is a DES-0001 change (Open Question 1).
- **Differs from DES-0001.** DES-0001 says new rules default to `deny`. These rules do
  not, because the tool rules need tools that are not installed by default and are slow,
  all three need `--base`, which a zero-config run does not have, and `deps.new-crate`
  flags normal, wanted changes (Open Question 2).

### 3.5 Security and risk

| Risk | Mitigation |
|---|---|
| A pass is taken as "the change is safe". | `explain` limits (R-017). |
| A malicious crate is approved by a quick review. | Help text says what to check; cargo-vet or `[bans] allow` for a hard gate. |
| `deps.deny` results change as the advisory database grows. This breaks "same result every time" (DES-0001 R-025). | Accepted: the rule is `allow` by default, a new advisory is a real new problem, and cargo-deny owns the fetch. crates.io data changes every day without the code changing. Open Question 4. |
| Parsing tool output breaks on a new release. | Minimum versions (R-004); unreadable output is `error` (R-012); T-015. |
| `deps.deny` exceptions live in `deny.toml`, so Foundry does not show them, though exceptions should be visible. | DES-0003 `integrity.gates` reports every `deny.toml` change. |
| One exception on a crate's `Cargo.toml` hides all its future new crates. | Open Question 3. |
| The tools build project code. | Same trust as running them directly (DES-0001 3.5). |

## 4. Alternatives Considered (Required)

| Alternative | Pros | Cons | Why rejected |
|---|---|---|---|
| **Do nothing:** run `cargo-semver-checks-action`, `cargo-deny-action` or cargo-audit from CI. | No new code. | A dropped step or missing tool leaves no trace; no shared output; nothing lists new crates. cargo-audit checks advisories only. | Leaves the Section 2 problems. |
| **GitHub `dependency-review-action`:** lists new and changed dependencies on a PR; checks advisories and licenses. | Ready to use; can block a PR. | GitHub PRs only, not local or for agents; no Foundry output. | Not part of `cargo foundry check`. Can run next to these rules. |
| **Public API snapshot** (`cargo-public-api`): commit the API as text; fail when it differs. | No base revision; the change shows in the diff. | Needs nightly; every addition needs a file update; does not know semver. | More work per change for the MVP. May come back later. |
| **Look up new crates on crates.io:** flag crates that are very new, have few downloads or no repository. | Targets made-up crate names that attackers registered. | Needs the network; results change every day; rate limits. | Breaks "same result every time" without the reasons that justify `deps.deny` (3.5). |
| **Require audits (`cargo-vet`) or an allowlist** in `foundry.toml`. | A hard supply-chain gate. | cargo-vet is heavy to set up; an allowlist copies cargo-deny `[bans] allow`. | Too heavy as a default. Projects can use either next to these rules. |

## 5. Testing (Required)

Tests use a temporary git repository with a Cargo workspace, a base branch and a change
branch. Fake `cargo-semver-checks` and `cargo-deny` binaries on `PATH` print output
captured from the minimum supported real versions, and log their arguments.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | Merge base | Base branch adds dependency A after the branch point; change adds B. | Only B reported; fake semver-checks gets the merge-base commit. | R-001 |
| T-002 | Bad base | No `--base`; `--base origin/nope`; shallow clone; folder not in git. | `not-run`; then `error` with fetch help three times. | R-002 |
| T-003 | Read only | Run all rules with uncommitted edits; then with a stale `Cargo.lock`. | Tracked files, index and refs unchanged. Stale lock: `error`, tools not called, cargo-deny got `--locked`. | R-003, R-005 |
| T-004 | Tool missing | Remove fake tools from `PATH`; then a fake that reports an old version. | Both rules `error` with install help. | R-004 |
| T-005 | Command | Workspace with crates `a`, `b`. | One call per crate with the exact arguments, through `$CARGO`, in the root. | R-006 |
| T-006 | API break | Fake reports two lints in `a`, one in `b`. | Three problems at `crates/a/Cargo.toml` and `crates/b/Cargo.toml`; an exception for `crates/a/**` covers two. | R-007 |
| T-007 | Unchecked crates | Crate `c` is new; baseline build of `b` fails; then a `publish = false` crate only; then a binary-only workspace. | Note for `c`; `error` naming `b`; then `error` with help twice. | R-008 |
| T-008 | cargo-deny results | No `deny.toml`; then fake stderr with two errors, one warning; then none, exit 0. | `error` with `cargo deny init`; then two problems and one note, `failed`; then `passed`. | R-009, R-010, R-011 |
| T-009 | Unreadable failure | Each fake tool exits 1 with unknown text or bad JSON. | `error` with a reason, never `passed` or `failed`. | R-012 |
| T-010 | New crates | Change adds direct `foo` (registry) and `bar` (git); `foo` pulls in new `baz`. | Two problems, sorted, at the member's `Cargo.toml`; one note naming `baz`. | R-013 |
| T-011 | Not new | Change bumps `serde`, moves a git dependency to a new commit, adds a workspace crate. | No problems; `passed`. | R-014 |
| T-012 | No lock | Delete `Cargo.lock`; then a base without one. | `error` both times. | R-015 |
| T-013 | Defaults | No `foundry.toml`. | All three listed as disabled. | R-016 |
| T-014 | Explain | `explain` each rule, JSON. | `limits` has the required statements. | R-017 |
| T-015 | Real tools (CI) | Run the real tools at the minimum versions on a fixture with one break and one advisory. | Same problems as the fakes. | R-007, R-010 |

## 7. Open Questions

1. **Shared base.** DES-0003 and this design both need a base revision. Proposal:
   one DES-0001 amendment adds `check --base REV`, since unknown flags are errors today.
   — maintainers
2. **Missing base, and default levels.** DES-0001 lets only the engine mark a rule
   `not-run`, with no reason shown. Should the engine skip rules that need `--base` when it
   is not given, and say why? If yes, these rules are `not-run` (`incomplete`, exit 0). If
   no, they are `error`, which fails the run at `deny`. Same need as DES-0003.
   Separately, DES-0001 3.4 should allow non-`deny` defaults for rules that need an outside
   tool or a base, or only give a review signal. — maintainers
3. **Exception scope.** One exception on a `Cargo.toml` hides every later new crate from
   that crate. Same question as DES-0002 "Exception scope". — maintainers
4. Should `deps.deny` take a parameter to run with a pinned advisory database and no fetch,
   so a required check gives the same result every time? — maintainers

## 8. Decision (Required)

- **Outcome:**
- **Date:**
- **Decided by:**
- **Rationale:**
- **Conditions / follow-ups:** Set the minimum supported tool versions before
  implementation.
