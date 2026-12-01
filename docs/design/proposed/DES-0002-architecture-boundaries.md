# DES-0002: Architecture boundaries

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

The [charter](../../charter.md) names "layers start to depend on each other" as the first
way code gets worse under AI-assisted change (goal G1). In Rust, the strongest
architecture tool is the crate boundary (principle 2): if `my-domain` does not list
`my-infra` in its `Cargo.toml`, the compiler stops it from using `my-infra`. One added line
removes that protection, and in a large diff a reviewer can miss it. This design adds a
[DES-0001](../accepted/DES-0001-cli-config-and-check-model.md) rule, `arch.crate-deps`.

The [research](../../research/ai-repo-problems.md) groups four problems under "the
codebase gets structurally worse" (Group A):

| # | Problem | Evidence (strength) | Covered by |
|---|---|---|---|
| A1 | Architecture and convention drift | Repeated, qualitative (weak) | Crate dependencies: here. Module `use` paths: need the compiler. |
| A2 | Duplication instead of reuse | Measured by vendors; correlation only (weak) | Non-goal: clone detection is noisy |
| A3 | Complexity and warnings rise and stay | Measured (CMU, NYU, SWE-CI) | Non-goal: Clippy has the lints; a general Clippy gate is a later design (DES-0006 leaves it out) |
| A4 | Unrelated edits | Repeated (weak) | Non-goal: a check cannot know the task (DES-0005 reports large diffs) |

The evidence is weak: A1 is repeated only in general terms, and the research found **no
primary source** showing agents adding forbidden `Cargo.toml` dependencies. We choose crate
dependencies anyway: the only part of Group A that is cheap, exact and the same on every
machine. Once a dependency is blocked, the compiler blocks its use. Section 8 asks for proof.

## 2. Problem Definition (Required)

A layered workspace (domain, infrastructure, API) has no checked record of which crate may
depend on which. The layering lives in people's heads or in `AGENTS.md`, which agents do
not always follow (research D1). An agent editing `my-domain` can add `my-infra` and the
code compiles and the tests pass. Each new dependency is small; together they remove the
layers. This affects maintainers of multi-crate workspaces that let agents change code.

### 2.1 Goals (Required)

- Write down in `foundry.toml` which workspace crates must not use which crates.
- Report every declared dependency that breaks a boundary, with its reason and the fix.
- Close easy bypasses: renamed, optional, target-specific and build dependencies, and
  boundaries that no longer match a crate.

### 2.2 Non-goals

- Indirect dependencies (`a -> b -> c`): need the resolved graph; see Section 7.
- Module boundaries inside a crate: need the compiler; use crates and `pub(crate)` (principle 2).
- A2 to A4: see the Section 1 table.
- Bans on third-party crates for the whole workspace: DES-0004 `deps.deny` (cargo-deny).

## 3. Solution (Required)

### 3.1 Overview

```toml
schema-version = 1

[rules]
"arch.crate-deps" = "deny"

[[boundaries]]
from = "my-domain"
must-not-use = ["my-infra", "my-api-*", "sqlx"]
reason = "Domain logic stays free of I/O, so it can be tested without a database."
```

The rule runs `cargo metadata --no-deps` once on the root manifest and checks each member's
declared dependencies. Levels, exceptions, statuses and reports work as in DES-0001.

### 3.2 Detailed design (Required)

#### Config: `[[boundaries]]`

| Key | Type | Required | Meaning |
|---|---|---|---|
| `from` | pattern | yes | Workspace crates the boundary applies to. |
| `must-not-use` | non-empty array of patterns | yes | Crates that `from` crates must not depend on directly. |
| `reason` | string, not blank | yes | Why. Shown in every problem. |
| `include-dev` | boolean | no, default `false` | Also check `[dev-dependencies]`. |

- Boundaries are numbered from 0 in file order, like DES-0001 exceptions.
- **Patterns:** one or more characters, each from `A-Z a-z 0-9 _ - *`. `*` matches zero or
  more characters; the whole name must match; ASCII case is ignored; `-` matches `_`. So
  `my-api-*` matches `my-api-http` and `My_Api_Grpc`, not `my-api` or `other-my-api-x`.
- `must-not-use` may name external crates for one layer (`sqlx` above). Workspace-wide bans
  belong in DES-0004 `deps.deny`; a crate banned in both gives two problems.

#### What is checked

`from` matches workspace members only; `must-not-use` matches the real package name, not
a rename. Only direct dependencies are checked:

| Declaration | Checked |
|---|---|
| `[dependencies]`, `[build-dependencies]` | Always |
| `[dev-dependencies]` | Only with `include-dev = true` |
| `optional = true`, `[target.'cfg(...)'.*]` | Always, whatever the features or host |
| `foo.workspace = true` | Always (Cargo reports the real package) |

One declaration gives one problem, citing the first boundary it breaks. The same package in
two sections gives two problems: both lines must go.

#### Problems

| Field | Value |
|---|---|
| `message` | `` `my-domain` depends on `my-infra` (as `infra`, normal); boundary #0 bans `my-infra`. Reason: Domain logic stays free of I/O, so it can be tested without a database. `` Adds `optional` and `target 'X'` when they apply. |
| `location` | The member's `Cargo.toml`, relative to the root, with the line of the dependency key when it can be found: the key (rename, else package name) in the section for its kind and target. |
| `help` | `` Remove `infra` from [dependencies], or move the code that needs `my-infra` to a crate boundary #0 allows. Changing a boundary is a policy change and needs its own review. `` |

A **stale boundary** (`from` matches no member) gives a problem with no file, so no
exception hides it (as in DES-0003): `` foundry.toml:14: boundary #2 (from "my-api-*")
matches no workspace crate. `` A `must-not-use` pattern that matches no dependency is not a
problem (external crates are banned early); one note lists patterns that match no crate.

Problems are sorted by member name, real dependency name, kind (normal, build, dev), target
(none first), then line (missing last), comparing bytes. Stale boundaries come last.

#### Results

| Case | Result |
|---|---|
| No boundaries | `passed`, note `no boundaries configured`. Cargo is not run. |
| `cargo metadata` fails, or its output cannot be parsed | `error`, fixed reason `` `cargo metadata` failed (exit N) `` or `` could not parse `cargo metadata` output ``; help: run it to see the error. Stderr is left out: it holds absolute paths (DES-0001 R-025). |
| Otherwise | As DES-0001: `failed` if a problem is not excepted, else `passed`. |

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | A boundary with a missing, unknown or mistyped key, an empty `must-not-use`, or a blank `reason` MUST be a config error, even when the rule is `allow`. | A typo never removes a boundary. | T-001 |
| R-002 | A pattern that is empty or has a character outside `A-Z a-z 0-9 _ - *` MUST be a config error. | Simple, predictable matching. | T-001 |
| R-003 | A pattern MUST match only whole names; `*` MUST match zero or more characters. | `my-api-*` does not catch `other-my-api-x`. | T-002 |
| R-004 | Matching MUST ignore ASCII case and treat `-` and `_` as equal. | A spelling variant cannot hide a violation. | T-002 |
| R-005 | `from` MUST match only workspace member package names. | Foundry governs the project's own crates. | T-003 |
| R-006 | `must-not-use` MUST match the real package name, and MUST NOT match the rename key or library name. | A rename is not a bypass. | T-004 |
| R-007 | The rule MUST read dependencies from `cargo metadata --format-version 1 --no-deps` for the root manifest, run with the cargo chosen by DES-0001 R-002. | Cargo's own data; no resolving or fetching. | T-005 |
| R-008 | The rule MUST check only direct dependencies. | MVP scope; see Section 7. | T-006 |
| R-009 | Normal and build dependencies MUST be checked; dev-dependencies MUST be checked only with `include-dev = true`. | Build scripts ship; tests often need other layers. | T-007 |
| R-010 | Optional and target-specific dependencies MUST be checked whatever the features or host. | Same result everywhere; `optional` is not a bypass. | T-008 |
| R-011 | Each declaration that breaks a boundary MUST give exactly one problem, citing the first matching boundary, with member, dependency, kind, boundary number and reason. | One fix per problem; the reason says why. | T-009 |
| R-012 | A problem MUST be located at the member's `Cargo.toml`, and SHOULD give the dependency key's line. | Exceptions and editors work on files. The line may be missing when not found. | T-010 |
| R-013 | A boundary whose `from` matches no member MUST give a problem with no file, with its `foundry.toml` line in the message. | A crate rename does not silently turn a boundary off, and no exception hides it. | T-011 |
| R-014 | A `must-not-use` pattern that matches no dependency MUST NOT give a problem; one that matches no member and no dependency in the workspace SHOULD be listed in a note. | External crates are banned before they are added; typos still show. | T-011 |
| R-015 | With no boundaries, the rule MUST pass with a note and MUST NOT run Cargo. | Works with no setup. | T-012 |
| R-016 | If `cargo metadata` fails or its output cannot be parsed, the result MUST be `error`, with a reason that does not contain Cargo's stderr. | Unfinished never passes; output stays the same on every machine. | T-013 |
| R-017 | Problems MUST be in the order given in Section 3.2. | Byte-identical output (DES-0001 R-025). | T-014 |

### 3.4 Compatibility and migration

- Adds top-level `[[boundaries]]`, a DES-0001 change (Section 7). Existing configs stay
  valid. The rule defaults to `deny` but passes with no boundaries, so CI keeps passing.
- `CheckContext` (today `root`, `cargo`, `params`) gains the parsed boundaries with their
  `foundry.toml` lines. `explain` describes the `[[boundaries]]` keys and the 3.5 limits.

### 3.5 Security and risk

| Risk | Mitigation |
|---|---|
| An agent removes or weakens a boundary, or adds an exception. | Principle 8 (rule changes get their own review); exceptions are always shown. Not caught by a check until DES-0003 reports boundary changes (Section 8). |
| Indirect or re-export bypass: `my-domain -> util -> my-infra`. | Not caught. Ban `util` too. `explain` lists this limit. |
| Code copied, `include!`d or pulled in with `#[path = "../../my-infra/src/x.rs"] mod x;`. | Not caught. `explain` lists this limit. |
| One exception covers a whole `Cargo.toml`. | Use exact paths, not globs, and name the allowed dependency in the reason. Narrower exceptions: Section 7. |
| A crate rename makes a boundary check nothing. | Stale-boundary problem (R-013). |
| A misspelled `must-not-use` pattern checks nothing. | Note for patterns that match nothing anywhere (R-014). A typo that matches another crate is not caught. |
| Cargo runs on untrusted code. | `cargo metadata` runs no build scripts or proc macros; `--no-deps` skips resolving and fetching. A `rust-toolchain.toml` can make rustup install another cargo over the network. Out of scope, as for every Cargo-based rule; set `RUSTUP_AUTO_INSTALL=0` to prevent it. |

## 4. Alternatives Considered (Required)

### 4.1 Do nothing: write the layering in `AGENTS.md`

- **Description:** Rely on instructions and review.
- **Why rejected:** Agents ignore or lose instruction files (research D1); review misses one line.

### 4.2 Use an existing tool: cargo-deny `bans`

- **Description:** Ban `my-infra` except as a direct dependency of listed crates
  (`wrappers`), with a reason. DES-0004 already runs cargo-deny (`deps.deny`).
- **Pros:** Mature; no new install with DES-0004. It says who may use a crate, so a new
  user from any crate is caught.
- **Cons:** One entry per banned crate, not per layer. No patterns, so each new crate needs
  an edit. Reads the resolved graph, so needs a lock file.
- **Why rejected:** Layering says what a crate may use, the opposite view. With patterns
  and one entry per layer, the check is small. To be confirmed by trying both (Section 8).

### 4.3 Stronger checks: module paths or the resolved graph

- **Description:** Check `use` paths with a rustc driver (for example cargo-pup, not
  tested), or walk the resolved graph.
- **Why rejected:** Module checks need nightly Rust. Graph checks change with features and
  platform, and may need the network. Indirect dependencies stay an open question.

### 4.4 Boundaries as rule parameters

- **Description:** An array of tables under `[rules."arch.crate-deps"]`.
- **Why rejected:** Still a DES-0001 change (parameters are only scalars), and nests deeper.

## 5. Testing (Required)

Tests run the built binary on temporary workspaces, with a fake `cargo` in `$CARGO` where noted.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | Bad boundaries | One run each: no `from`; no `must-not-use`; no `reason`; `must-not-use = []`; `must-not-use = "x"`; `include-dev = "yes"`; blank `reason`; `include_dev` typo; patterns `""`, `"a b"`, and `from = "a/b"`. Repeat one with the rule at `allow`. | Exit 2, config error with key path, every time. | R-001, R-002 |
| T-002 | Patterns | Unit table: `my-api-*` vs `my-api-http`, `My_Api_Grpc`, `my-api`, `other-my-api-x`; `my-*api` vs `my-api`. | Match, match, no, no; match. | R-003, R-004 |
| T-003 | `from` is members only | `from = "serde"`, an external crate members use. | Only the stale-boundary problem. | R-005 |
| T-004 | Rename | `infra = { package = "my-infra" }` with `[lib] name = "storage"`; ban `infra`, `storage`, then `my-infra`. | First two: none. `my-infra`: one problem. | R-006 |
| T-005 | Cargo call | Fake cargo logs its arguments; run from a member directory. | One call with `metadata --format-version 1 --no-deps`, targeting the root `Cargo.toml`. | R-007 |
| T-006 | Direct only | `a -> b -> c`; boundary bans `a -> c`. | No problem. | R-008 |
| T-007 | Kinds | Banned crate as normal, build and dev dependency; `include-dev` off, then on. | Off: 2 problems. On: 3. | R-009 |
| T-008 | Optional and target | Banned crate as `optional` and under `cfg(windows)`, on any host. | 2 problems. | R-010 |
| T-009 | One problem each | Dependency matches boundaries #0 and #1. | One problem citing #0, with member, dependency, kind and reason. | R-011 |
| T-010 | Location | Violation on line 12 of `crates/a/Cargo.toml`; JSON. | `crates/a/Cargo.toml`, line 12. | R-012 |
| T-011 | Stale and unused | `from = "gone"`; `must-not-use = ["sqlx", "my-infar"]`, no `sqlx`; an exception for `foundry.toml`. | One problem with no file, `foundry.toml` line in the message, not excepted; no problem for `sqlx` or `my-infar`; one note listing both. | R-013, R-014 |
| T-012 | No boundaries | No `[[boundaries]]`; fake cargo. | `passed`, note shown, cargo not called. | R-015 |
| T-013 | Cargo fails | Fake cargo prints an absolute path to stderr and exits 101; then prints bad JSON. | `error` with the fixed reason, no stderr text; exit 1. | R-016 |
| T-014 | Order | Violations in shuffled member order; run twice. | Sorted as Section 3.2; byte-identical. | R-017 |

## 7. Open Questions

- **DES-0001 change.** Add `[[boundaries]]` and its config errors in schema version 1? We
  propose yes: it only adds a key, and an older Foundry rejects the file rather than ignore
  it. One amendment should also cover the list parameters and config access that DES-0003
  and DES-0005 ask for. — maintainers
- **Exception scope.** Should exceptions match a dependency name, not just a file?
  DES-0004 `deps.new-crate` has the same problem with `Cargo.lock`; decide once. — maintainers
- **Indirect dependencies and re-exports.** Is a resolved-graph mode worth its cost? — maintainers
- **Allow lists or layers.** Support allow lists or ordered layers later (`layers =
  [["app"], ["api-*"], ["domain"]]`)? Ban lists come first: they can name crates not yet
  added. — maintainers
- **Evidence.** Find agent PRs that added cross-layer dependencies (research, Observation 2). — maintainers

## 8. Decision (Required)

- **Outcome:**
- **Date:**
- **Decided by:**
- **Rationale:**
- **Conditions / follow-ups:** DES-0003 `integrity.foundry-policy` must also report a
  removed boundary or `must-not-use` pattern, a changed `from` and `include-dev` turned on,
  and use `arch.crate-deps` in its examples. Before building, try cargo-deny `bans` on the
  test workspaces and record what it cannot express. After release (charter G6): planted
  cross-layer dependencies caught in five sample workspaces, and real agent PRs found that
  the rule would have flagged.
