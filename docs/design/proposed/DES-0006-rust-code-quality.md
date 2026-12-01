# DES-0006: Rust code quality profile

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

The [research](../../research/ai-repo-problems.md) (E1) lists Rust habits seen in
AI-written code: `clone` to satisfy the borrow checker, `unwrap` and `expect` everywhere,
nested `Arc<Mutex<…>>`, `panic!` instead of `Result`, needless `unsafe`, and poor type
design.

The evidence is weak. It is forum and Hacker News posts
([1](https://users.rust-lang.org/t/using-ai-to-generate-rust-code/128758),
[2](https://users.rust-lang.org/t/how-frequently-do-you-edit-ai-generated-code/142122),
[3](https://users.rust-lang.org/t/recent-explosion-in-rust-rewrites-and-reimplementations-with-llms-thoughts/142939),
[4](https://news.ycombinator.com/item?id=48210573)). No field study of `unsafe` or Clippy
warnings in agent-written Rust was found. The closest measured result is not about Rust:
in repos that adopted Cursor, static-analysis warnings rose 30.3% and stayed
([He et al.](https://arxiv.org/abs/2511.04427)).

Clippy and rustc already have lints for most of these habits. Facts checked on Clippy
0.1.94:

- Most of these lints are off by default (restriction, pedantic and nursery groups).
- `--message-format=json` gives lint name, level, file, line and rendered text.
- `-W lint` after `--` wins over `[lints]` in `Cargo.toml`; in-code `#[allow]` wins over `-W`.
- Clippy also exits non-zero for deny-level lints, not only for compile errors.
- rustc's `unsafe_code` reports each `unsafe` use; Clippy's `undocumented_unsafe_blocks`
  reports an `unsafe` block without a `// SAFETY:` comment.

[DES-0001](../accepted/DES-0001-cli-config-and-check-model.md) gives the base: rules,
levels, path-based exceptions with reasons, and statuses.

## 2. Problem Definition (Required)

Clippy can catch most of these habits, but in practice it does not:

- A project must find and turn on about 20 lints that are off by default.
- The results are not in the Foundry report, so Foundry levels and reasoned exceptions do
  not apply to them.
- There is no single place that says which crates may use `unsafe`, and why. An
  `#![allow(unsafe_code)]` hidden in a crate is easy to miss.

### 2.1 Goals (Required)

- Turn on a fixed, documented set of Clippy and rustc lints for E1, and report each
  finding as a Foundry problem with file and line.
- A per-crate `unsafe` policy: `unsafe` only where a Foundry exception with a reason
  allows it, and every `unsafe` block explained.
- No new code analysis.

### 2.2 Non-goals

- New lints or analysis. Clippy already does it with type information (principle 4).
  Gaps go to Clippy upstream.
- Judging type design (near-duplicate enums, structs that "paint itself in a corner"). Not
  checkable; only weak lints are offered, off by default.
- Finding needless `Arc<Mutex<T>>` in general. No Clippy lint does this.
- A general Clippy gate (all default lints, `-D warnings`). Separate design.
- Finding new `#[allow]` or config edits that silence these lints. DES-0003.
- `unsafe` in dependencies. DES-0004.
- Proving `unsafe` code is sound. That needs Miri or review.
- Linting tests, examples and benches. `unwrap` in tests is normal.

## 3. Solution (Required)

### 3.1 Overview

Three rules turn on lints and share one Clippy run. Foundry maps each finding to a
problem; DES-0001 then applies levels and exceptions.

| Rule | Lints | Reports | Default level |
|---|---|---|---|
| `rust.unsafe-code` | `unsafe_code` (rustc) | Any `unsafe`. | `deny` |
| `rust.safety-comments` | `clippy::undocumented_unsafe_blocks`, `clippy::missing_safety_doc` | `unsafe` block without `// SAFETY:`; public `unsafe fn` without a `# Safety` doc. | `deny` |
| `rust.idioms` | Enabled groups below | E1 habits. | `warn` |

### 3.2 Detailed design (Required)

#### Lint groups

`rust.idioms` has one boolean parameter per group.

| Parameter | Default | Lints | Habit |
|---|---|---|---|
| `panics` | `true` | `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented` | `panic!` instead of `Result` |
| `clones` | `true` | `redundant_clone`, `implicit_clone`, `clone_on_ref_ptr` | Clone overuse |
| `shared-state` | `true` | `rc_mutex`, `mutex_atomic`, `mutex_integer`, `arc_with_non_send_sync`, `await_holding_lock` | `Arc<Mutex>` misuse |
| `types` | `false` | `large_enum_variant`, `type_complexity`, `too_many_arguments`, `fn_params_excessive_bools`, `struct_excessive_bools`, `result_unit_err` | Poor type design (weak signal) |

All `rust.idioms` lints are `clippy::` lints. The list changes only by a new design.

Per-crate `unsafe` policy uses DES-0001 exceptions:

```toml
[rules]
"rust.idioms" = { level = "warn", clones = false }

[[exceptions]]
rule = "rust.unsafe-code"
path = "crates/ffi/**"
reason = "FFI bindings to libfoo"
```

An exception for `rust.unsafe-code` does not cover `rust.safety-comments`, so excepted
crates still need `// SAFETY:` comments.

#### Running Clippy

- First `$CARGO clippy --version` (`$CARGO` as in DES-0001 R-002), then
  `$CARGO clippy --workspace --message-format=json -- -W <lint> ...`, one sorted `-W` per
  lint of each enabled rule and group. One run per `check`; none when all are `allow`.
- No `--all-targets`: libraries, binaries and build scripts are linted; tests, examples
  and benches are not.
- `-W`, not `-D`: the Foundry level decides what blocks. No flag that overrides in-code
  lint attributes (`--force-warn`, `--cap-lints`).
- Environment passed through, plus `CARGO_TERM_COLOR=never`. Output is captured, never
  printed while Clippy runs.

#### Mapping

| Clippy output | Result |
|---|---|
| Warning or error whose lint belongs to the rule | One problem (below). |
| Lint not in any enabled `rust.*` rule | Ignored. |
| Error with no lint name (compile error) | Every enabled `rust.*` rule is `error`: "code does not compile"; help: run `cargo check`. |
| Clippy missing, cannot start, crashes, or output is not valid JSON | `error`, with install help when Clippy is missing. |
| `unknown lint` for a profile lint (old toolchain) | `error`; help names the minimum toolchain. |

A problem's message is the lint name and Clippy's message (``clippy::unwrap_used: used
`unwrap()` on an `Option` value``). Its location is the primary span's root-relative file
and line; a span outside the root gives no file, so it cannot be excepted. Help is
Clippy's help, else ``run `cargo clippy --explain <lint>` ``. Output is Clippy's rendered
text. Problems are sorted by file, line and lint; duplicates are kept once.

`explain` lists each rule's lints and its limits: it compiles project code; in-code
`#[allow]` silences it, `[lints]` does not; a pass does not mean the code is sound or
idiomatic.

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | When a `rust.*` rule is enabled, Foundry MUST run Clippy once per `check` with the command in 3.2 and `-W` for exactly the lints of enabled rules and groups. | One known command; no extra lints. | T-001 |
| R-002 | Foundry MUST NOT run Clippy when every `rust.*` rule is `allow`. | No cost when off. | T-002 |
| R-003 | Each kept message MUST become one problem with lint name, root-relative file and line, help and rendered output. | Clear, fixable feedback (G3). | T-003 |
| R-004 | Messages for lints outside enabled `rust.*` rules MUST NOT become problems, even at error level. | The profile reports only what it turned on. | T-004 |
| R-005 | A compile error, missing Clippy, start failure, crash, bad JSON or unknown profile lint MUST make every enabled `rust.*` rule `error` with a reason. | Unfinished never passes (DES-0001 R-014). | T-005, T-006 |
| R-006 | `rust.unsafe-code` MUST report every finding of rustc's `unsafe_code` lint. | Per-crate policy lives in visible exceptions. | T-007 |
| R-007 | `rust.safety-comments` MUST report every finding of `undocumented_unsafe_blocks` and `missing_safety_doc`, also in crates excepted from `rust.unsafe-code`. | Allowed `unsafe` is still explained. | T-007 |
| R-008 | Each `rust.idioms` group parameter MUST turn on or off exactly its group's lints, with the defaults in 3.2. | Predictable profile. | T-008 |
| R-009 | Problems MUST be sorted by file, line and lint, with duplicates removed. | Same output every time (DES-0001 R-025). | T-009 |
| R-010 | Foundry MUST NOT pass flags that override in-code lint attributes. | Clippy's own `#[allow]` keeps working. | T-010 |
| R-011 | Foundry MUST NOT print Clippy output while it runs. | JSON output stays valid. | T-011 |
| R-012 | `explain` for each `rust.*` rule MUST list its lints and state the limits in 3.2. | No false promises (principle 11). | T-012 |

### 3.4 Compatibility and migration

- New rules; no config change for current users.
- `rust.unsafe-code` and `rust.safety-comments` default to `deny` (DES-0001 3.4). A
  project with `unsafe` fails on upgrade until it adds exceptions and `// SAFETY:` comments.
- `rust.idioms` defaults to `warn`, because a project can have hundreds of `unwrap` calls
  and the evidence is weak. This differs from DES-0001 3.4; see Open Questions.
- Project `[lints]` settings for profile lints are overridden by `-W`. Turn a lint off
  with a group parameter, an exception or in-code `#[allow]`.
- New Clippy versions can change findings. Projects pin the toolchain with
  `rust-toolchain.toml`.

### 3.5 Security and risk

| Risk | Mitigation |
|---|---|
| Clippy compiles project code (build scripts, proc macros). | Same as running cargo; `explain` says so. |
| An agent adds `#[allow(clippy::unwrap_used)]` or `#[allow(unsafe_code)]`. | DES-0003 flags new `#[allow]`. |
| A broad exception (`path = "**"`) allows `unsafe` everywhere. | Shown in every report; policy edits reviewed (principle 8, DES-0003). |
| Too much noise, so the rules get turned off. | `rust.idioms` at `warn`; groups can be turned off one by one. |
| A second Clippy run adds CI time. | Cargo reuses dependency builds; to be measured. |

## 4. Alternatives Considered (Required)

### 4.1 Do nothing: document a recommended `[workspace.lints]` block

- **Description:** Publish the lint list; projects copy it into `Cargo.toml`.
- **Pros:** No code. Uses Clippy alone.
- **Cons:** Results stay outside the Foundry report. No reasoned exceptions. The
  `unsafe` policy stays spread across crates.
- **Why rejected:** Misses goals 1 and 2. Worth publishing as well.

### 4.2 Write lints into `Cargo.toml` for the project

- **Why rejected:** Changes project settings (G5) and mixes policy with dependencies
  (DES-0001 4.4).

### 4.3 Own analysis (for example with `syn`)

- **Why rejected:** Clippy already does this, with type information (principle 4).

### 4.4 One Foundry rule per lint

- **Description:** About 20 rules, each with its own level and exceptions.
- **Why rejected:** Large surface for an MVP; in-code `#[allow]` already gives per-lint
  control. Can be added later.

### 4.5 cargo-geiger for `unsafe`

- **Why rejected:** Counts `unsafe` per crate, but gives no locations, no per-crate
  policy with reasons, and no `// SAFETY:` check. May fit dependency review (DES-0004).

## 5. Testing (Required)

Tests use fixture workspaces with known findings and a fake `cargo` in `$CARGO`.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | Command | All rules on, `clones = false`; fake cargo logs calls. | One `clippy` call; `-W` for exactly the enabled lints, sorted; no `--all-targets`. | R-001 |
| T-002 | All off | All `rust.*` rules `allow`. | No `clippy` call. | R-002 |
| T-003 | Mapping | Fixture with one `unwrap`; JSON output. | One `rust.idioms` problem: lint name, file, line, help, output. | R-003 |
| T-004 | Other lints | Fixture with a deny-level correctness lint and a default style warning. | No problems from them; rules not `error`. | R-004 |
| T-005 | Compile error | Fixture with a type error. | All enabled `rust.*` rules `error`, "code does not compile". | R-005 |
| T-006 | Tool failures | Fake cargo: no Clippy, crash, bad JSON, `unknown lint`. | `error` with reason each time; install or toolchain help. | R-005 |
| T-007 | `unsafe` policy | `unsafe` in `crates/app` and `crates/ffi`; exception for `crates/ffi/**`; one block in `ffi` without `// SAFETY:`. | `unsafe-code`: `app` fails, `ffi` excepted. `safety-comments`: `ffi` block fails. | R-006, R-007 |
| T-008 | Groups | Each group on and off in turn. | Only that group's lints passed and reported. | R-008 |
| T-009 | Order | Same finding in lib and bin target; findings in two files. | Sorted; no duplicate; byte-identical over runs. | R-009 |
| T-010 | In-code allow | `#[allow(clippy::unwrap_used)]` on the `unwrap`. | No problem; no override flag in the call. | R-010 |
| T-011 | Quiet run | `--format json` with findings. | stdout is one JSON document; no Clippy text outside `output`. | R-011 |
| T-012 | `explain` | Each `rust.*` rule. | Lints and limits listed. | R-012 |

## 6. Open Questions

- Sharing one Clippy run needs a per-`check` cache in `foundry-core`; today each `Rule`
  runs alone. Is this an implementation detail, or does it need a DES-0001 amendment? —
  maintainers
- `rust.idioms` defaults to `warn`, but DES-0001 3.4 says new rules default to `deny`.
  Accept the exception, or amend DES-0001 to let a rule choose? — maintainers
- Should Foundry skip profile lints the project already sets in `[lints]`, so
  `Cargo.toml` wins? — maintainers
- Should `rust.safety-comments` also lint tests, with a second Clippy run? — maintainers
- Minimum Clippy version: the oldest one that has every profile lint. — implementer
- Measure on agent-written Rust PRs which groups help, before keeping them on by default
  (principle 12). — maintainers

## 7. Decision (Required)

- **Outcome:**
- **Date:**
- **Decided by:**
- **Rationale:**
- **Conditions / follow-ups:**
