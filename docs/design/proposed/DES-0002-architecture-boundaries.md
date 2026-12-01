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
removes that protection, and in a large diff a reviewer can miss it.

[DES-0001](../accepted/DES-0001-cli-config-and-check-model.md) defines rules, levels,
statuses, exceptions and reports. This design adds one rule, `arch.crate-deps`, and the
config it reads.

What the [research](../../research/ai-repo-problems.md) says about Group A:

| # | Problem | Evidence | Deterministic check | Here |
|---|---|---|---|---|
| A1 | Architecture and convention drift | Repeated, qualitative | Crate edges: yes. Module edges: needs name resolution. | Crate edges: core |
| A2 | Duplication instead of reuse | Measured (vendor, correlational) | Clone detection: noisy, needs tuning | Non-goal |
| A3 | Complexity and warnings rise and stay | Measured (CMU, NYU, SWE-CI) | Through Clippy lints | DES-0006 |
| A4 | Unrelated edits | Repeated | Needs the task's intent | Non-goal |

The evidence for the core is weak. A1 is the most repeated complaint, but in general terms,
and the research found **no primary source** showing agents adding forbidden `Cargo.toml`
dependencies. We choose crate edges anyway: it is the only part of Group A that is cheap,
exact and the same on every machine, and the compiler enforces the rest of the boundary.
Whether it helps must be measured (Section 8).

`cargo metadata --format-version 1 --no-deps` lists each member's declared dependencies
(real package `name`, `rename`, `kind`, `optional`, `target`) without resolving the graph,
using the network or running build scripts.

## 2. Problem Definition (Required)

A workspace split into layered crates (domain, infrastructure, API) has no checked record
of which crate may depend on which. The layering lives in people's heads or in `AGENTS.md`,
which agents do not always follow (research D1). An agent editing `my-domain` that needs a
type from `my-infra` can add the dependency: the code compiles and the tests pass. Each
edge is small; together they remove the layers. This affects maintainers of long-lived
multi-crate workspaces that let agents change code.

### 2.1 Goals (Required)

- Write down in `foundry.toml` which workspace crates must not depend on which crates.
- Report every declared dependency that breaks a boundary, the same way every time, with
  the boundary, its reason and the fix.
- Close easy bypasses: renamed, optional, target-specific and build dependencies, and
  boundaries that no longer match a crate.

### 2.2 Non-goals

- Transitive edges (`a -> b -> c`): need a different model; see Section 7.
- Module boundaries inside a crate: need name resolution; use crates and `pub(crate)`
  (principle 2).
- Duplication (A2): clone detection is noisy; the evidence is vendor data.
- Complexity and warnings (A3): Clippy has these lints; see DES-0006.
- Unrelated edits (A4): a check cannot know the task. Change size: DES-0005.
- A removed or weakened boundary in a diff: DES-0003. Third-party bans: DES-0004.

## 3. Solution (Required)

### 3.1 Overview

```toml
schema-version = 1

[rules]
"arch.crate-deps" = "deny"

[[boundaries]]
from = "my-domain"
deny = ["my-infra", "my-api-*", "sqlx"]
reason = "Domain logic stays free of I/O, so it can be tested without a database."
```

The rule runs `cargo metadata --no-deps` once and matches each member's declared
dependencies against the boundaries. The DES-0001 engine does the rest.

### 3.2 Detailed design (Required)

#### Config: `[[boundaries]]`

| Key | Type | Required | Meaning |
|---|---|---|---|
| `from` | pattern | yes | Workspace crates the boundary applies to. |
| `deny` | non-empty array of patterns | yes | Crates `from` crates must not depend on directly. Workspace or external. |
| `reason` | string, not blank | yes | Why. Shown in every problem. |
| `include-dev` | boolean | no, default `false` | Also check `[dev-dependencies]`. |

Any other key, a missing key, a wrong type, an empty `deny`, a blank `reason` or a bad
pattern is a config error, reported as DES-0001 defines. Boundaries are numbered from 1 in
file order, and are validated even when the rule is `allow`.

**Patterns:** at least one of `A-Z a-z 0-9 _ - *`. `*` matches zero or more characters.
The whole name must match. ASCII case is ignored; `-` matches `_`. So `my-api-*` matches
`my-api-http` and `My_Api_Grpc`, not `my-api` or `other-my-api-x`.

#### What is checked

`from` matches workspace member package names only. `deny` matches the dependency's real
package name, never its rename key or library name. Only direct dependencies are checked.

| Declaration | Checked |
|---|---|
| `[dependencies]`, `[build-dependencies]` | Always |
| `[dev-dependencies]` | Only with `include-dev = true` |
| `optional = true`, `[target.'cfg(...)'.*]` | Always, whatever the features or host |
| `foo.workspace = true` | Always (Cargo reports the real package) |

A declaration that breaks several boundaries gives one problem, citing the first. The same
package in two sections gives two problems: both lines must go.

#### Problems

| Field | Value |
|---|---|
| `message` | `` `my-domain` has a normal dependency on `my-infra` (declared as `infra`), which boundary #1 forbids (deny "my-infra"). Reason: Domain logic stays free of I/O, so it can be tested without a database. `` Adds `(optional)` and `for target 'X'` when they apply. |
| `location` | The member's `Cargo.toml`, root-relative; line of the dependency key when found (`toml_edit` spans, a new dependency). |
| `help` | `` Remove `infra` from [dependencies], or move the code that needs `my-infra` to a crate boundary #1 allows. Changing a boundary is a policy change and needs its own review. `` |

A **stale boundary** (its `from` matches no member) checks nothing, so it gives a problem
at its line in `foundry.toml`: `` Boundary #2 (from "my-api-*") matches no workspace
crate. `` A `deny` pattern that matches nothing is normal: external crates are often
denied before anyone adds them.

Order: member, dependency, kind (normal, build, dev), target, line; stale boundaries last.

#### Results

| Case | Result |
|---|---|
| No boundaries | `passed`, note `no boundaries configured`. Cargo is not run. |
| `cargo metadata` fails, or its output cannot be parsed | `error`, reason with the last 20 lines of stderr. |
| Otherwise | As DES-0001: `failed` if a problem is not excepted, else `passed`. |

**Exceptions** match the problem's file, here a whole `Cargo.toml`, so one exception
covers every boundary problem in that file, now and later. Name the allowed dependency in
the reason.

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | A boundary with a missing, unknown or mistyped key, an empty `deny`, or a blank `reason` MUST be a config error. | A typo never removes a boundary. | T-001 |
| R-002 | A pattern that is empty or has a character outside `A-Z a-z 0-9 _ - *` MUST be a config error. | Simple, predictable matching. | T-001 |
| R-003 | A pattern MUST match only whole names; `*` MUST match zero or more characters. | `my-api-*` does not catch `other-my-api-x`. | T-002 |
| R-004 | Matching MUST ignore ASCII case and treat `-` and `_` as equal. | A spelling variant cannot hide a violation. | T-002 |
| R-005 | `from` MUST match only workspace member package names. | Foundry governs the project's own crates. | T-003 |
| R-006 | `deny` MUST match the real package name, and MUST NOT match the rename key or library name. | A rename is not a bypass. | T-004 |
| R-007 | The rule MUST read dependencies from `cargo metadata --format-version 1 --no-deps`, run with the cargo chosen by DES-0001 R-002. | Cargo's own data; no network. | T-005 |
| R-008 | The rule MUST check only direct dependencies. | MVP scope; see Section 7. | T-006 |
| R-009 | Normal and build dependencies MUST be checked; dev-dependencies MUST be checked only with `include-dev = true`. | Build scripts ship; tests often need other layers. | T-007 |
| R-010 | Optional and target-specific dependencies MUST be checked whatever the features or host. | Same result everywhere; `optional` is not a bypass. | T-008 |
| R-011 | Each declaration that breaks a boundary MUST give exactly one problem, citing the first matching boundary, with member, dependency, kind, boundary number and reason. | One fix per problem; the reason says why. | T-009 |
| R-012 | A problem MUST be located at the member's `Cargo.toml`, and SHOULD give the dependency key's line. | Exceptions and editors work on files. The line may be missing when not found. | T-010 |
| R-013 | A boundary whose `from` matches no member MUST give a problem at its line in `foundry.toml`. | A crate rename does not silently turn a boundary off. | T-011 |
| R-014 | A `deny` pattern that matches no dependency MUST NOT give a problem. | External crates are denied before they are added. | T-011 |
| R-015 | With no boundaries, the rule MUST pass with a note and MUST NOT run Cargo. | Works with no setup. | T-012 |
| R-016 | If `cargo metadata` fails or its output cannot be parsed, the result MUST be `error`. | Unfinished never passes. | T-013 |
| R-017 | Problems MUST be in the order given in Section 3.2. | Byte-identical output (DES-0001 R-025). | T-014 |

### 3.4 Compatibility and migration

- Adds the top-level `[[boundaries]]` key. DES-0001 rejects unknown keys, so this needs a
  DES-0001 amendment (Section 7). Existing configs stay valid.
- The new rule defaults to `deny` but passes without boundaries, so upgrading does not fail
  CI.

### 3.5 Security and risk

| Risk | Mitigation |
|---|---|
| An agent removes a boundary or adds an exception. | Principle 8; diff check in DES-0003; exceptions always shown. |
| Transitive or re-export bypass: `my-domain -> util -> my-infra`. | Not caught. Deny `util` too. `explain` states it. |
| Code copied or `include!`d instead of depended on. | Not caught (A2). `explain` states it. |
| One exception covers a whole `Cargo.toml`. | Exact paths; reasons name the dependency; Section 7. |
| A crate rename makes a boundary check nothing. | Stale-boundary problem (R-013). |
| Cargo runs on untrusted code. | `--no-deps` runs no build scripts. |

## 4. Alternatives Considered (Required)

### 4.1 Do nothing: write the layering in `AGENTS.md`

- **Description:** Rely on instructions and review.
- **Why rejected:** Agents ignore or lose instruction files (research D1); review misses one line.

### 4.2 Use an existing tool: cargo-deny `bans` with `wrappers`

- **Description:** Deny `my-infra` everywhere except under listed direct parents.
- **Pros:** Mature and widely used; Foundry could run it.
- **Cons:** Written per denied crate, not per layer; no patterns, so each new crate needs an
  edit; no reason per boundary; resolves the full graph (lock file, features); a second
  config file.
- **Why rejected:** The check is small over Cargo's own data, so wrapping cargo-deny adds an
  install without saving much code. To be confirmed by trying both (Section 8).

### 4.3 Stronger checks: module paths (for example cargo-pup, not tested) or the full graph

- **Description:** Check `use` paths through a rustc driver, or walk the resolved graph.
- **Why rejected:** Need nightly Rust, or depend on features, platform and network. Crates
  give the boundary on stable Rust. Transitive edges stay an open question.

## 5. Testing (Required)

Tests run the built binary on temporary multi-crate workspaces, with a fake `cargo` in
`$CARGO` where noted.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | Bad boundaries | One run each: no `from`; `deny = []`; blank `reason`; `include_dev` typo; `deny = ["a b"]`. | Exit 2, config error with key path. | R-001, R-002 |
| T-002 | Patterns | Unit table: `my-api-*` vs `my-api-http`, `My_Api_Grpc`, `my-api`, `other-my-api-x`. | Match, match, no, no. | R-003, R-004 |
| T-003 | `from` is members only | `from = "serde"`, an external crate members use. | Only the stale-boundary problem. | R-005 |
| T-004 | Rename | `infra = { package = "my-infra" }` with `[lib] name = "storage"`; deny `infra`, `storage`, then `my-infra`. | First two: none. `my-infra`: one problem. | R-006 |
| T-005 | Cargo call | Fake cargo logs its arguments. | One call: `metadata --format-version 1 --no-deps`. | R-007 |
| T-006 | Direct only | `a -> b -> c`; boundary denies `a -> c`. | No problem. | R-008 |
| T-007 | Kinds | Denied crate as normal, build and dev dependency; `include-dev` off, then on. | Off: 2 problems. On: 3. | R-009 |
| T-008 | Optional and target | Denied crate as `optional` and under `cfg(windows)`, on any host. | 2 problems. | R-010 |
| T-009 | One problem each | Dependency matches boundaries #1 and #2. | One problem citing #1, with member, dependency, kind and reason. | R-011 |
| T-010 | Location | Violation on line 12 of `crates/a/Cargo.toml`; JSON. | `crates/a/Cargo.toml`, line 12. | R-012 |
| T-011 | Stale and unused | `from = "gone"`; `deny = ["sqlx"]` with no `sqlx`. | One problem at the `gone` boundary in `foundry.toml`; none for `sqlx`. | R-013, R-014 |
| T-012 | No boundaries | No `[[boundaries]]`; fake cargo. | `passed`, note shown, cargo not called. | R-015 |
| T-013 | Cargo fails | Fake cargo exits 101; then prints bad JSON. | `error` with stderr in the reason; exit 1. | R-016 |
| T-014 | Order | Violations in shuffled member order; run twice. | Sorted as Section 3.2; byte-identical. | R-017 |

## 6. FAQ

**Q: Why deny lists, not allow lists?**

A: Deny lists can name external crates before anyone adds them, and are easy to adopt step
by step.

## 7. Open Questions

- **DES-0001 change.** DES-0001 allows only `schema-version`, `[rules]` and
  `[[exceptions]]`, and rule parameters are only strings, integers and booleans. This
  design needs an amendment that adds `[[boundaries]]` (schema version 1) and its config
  errors, and gives rules read access to it. The other option is array and table parameter
  types. — maintainers
- **Exception scope.** Should exceptions match more than a file (for example a dependency
  name), so one exception does not cover a whole `Cargo.toml`? — maintainers
- **Transitive edges and re-exports.** Is a resolved-graph mode worth its cost? — maintainers
- **Allow lists or layers** (`layers = [["app"], ["api-*"], ["domain"]]`). — maintainers
- **Evidence.** Find real agent PRs that added cross-layer dependencies (research,
  Observation 2). — maintainers

## 8. Decision (Required)

- **Outcome:**
- **Date:**
- **Decided by:**
- **Rationale:**
- **Conditions / follow-ups:** Before implementation, try cargo-deny `bans` on the same
  test workspaces and record what it cannot express. After release, measure whether the
  rule catches real changes (charter G6).
