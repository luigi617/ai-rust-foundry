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

What the [research](../../research/ai-repo-problems.md) says about Rust habits in AI code:

| # | Problem | Evidence | Deterministic check | Here |
|---|---|---|---|---|
| E1 | `unwrap`, `expect`, `panic!` instead of `Result` | Repeated | Yes (Clippy) | `code.idioms` |
| E1 | `clone` overuse; nested `Arc<Mutex<…>>` | Repeated | Partly; few lints | `code.idioms`, in part |
| E1 | Needless `unsafe` | Repeated | Each use: yes. "Needless": no | `code.unsafe`, `code.safety-comments` |
| E1 | Poor type design | Repeated | Weak signals only | `types` group, off |
| A3 | Complexity and warnings rise and stay | Measured, not Rust | Needs a baseline | Non-goal |

The evidence for E1 is weak. It comes from forum and Hacker News posts
([1](https://users.rust-lang.org/t/using-ai-to-generate-rust-code/128758),
[2](https://users.rust-lang.org/t/how-frequently-do-you-edit-ai-generated-code/142122),
[3](https://users.rust-lang.org/t/recent-explosion-in-rust-rewrites-and-reimplementations-with-llms-thoughts/142939),
[4](https://news.ycombinator.com/item?id=48210573)). No field study of `unsafe` or Clippy
warnings in agent-written Rust was found. For A3, in repos that adopted Cursor,
static-analysis warnings rose 30.3% and stayed up
([He et al.](https://arxiv.org/abs/2511.04427)).

Facts checked on Clippy 0.1.94:

- 16 of the 23 lints in this design are off by default in edition 2021.
- `-W` after `--` wins over `[lints]` in `Cargo.toml`; in-code `#[allow]` wins over `-W`;
  `--force-warn` wins over in-code `#[allow]`.
- A deny-level lint in one crate (for example `clippy::eq_op`, on by default) stops Cargo
  before it lints the crates that depend on it. `--cap-lints warn` lowers every lint to a
  warning, so all crates are linted. It never turns on an allowed lint.

## 2. Problem Definition (Required)

Clippy can catch most of these habits, but in practice it does not:

- A project must find and turn on 16 lints that are off by default.
- The results are not in the Foundry report, so levels and reasoned exceptions do not apply.
- No single place says which crates may use `unsafe`, and why. A hidden
  `#![allow(unsafe_code)]` is easy to miss.

### 2.1 Goals (Required)

- Turn on a fixed, documented set of Clippy and rustc lints for the habits above, and
  report each finding as a Foundry problem with file and line.
- A per-crate `unsafe` policy: `unsafe` only where a Foundry exception with a reason
  allows it, and every `unsafe` block explained.

### 2.2 Non-goals

- New lints or analysis. See 4.2. Gaps go to Clippy upstream.
- Judging type design. No reliable check exists; the `types` group gives weak signals.
- Finding needless `Arc<Mutex<T>>` in general. No Clippy lint does this.
- A general Clippy gate (`-D warnings`) and warning growth (A3). Needs a baseline; separate.
- Security scanning beyond `unsafe` (C2). Not covered; no mature Rust scanner to integrate.
- Finding new `#[allow]` or config edits that silence lints. DES-0003.
- `unsafe` in dependencies. Not covered; a later design may use cargo-geiger.
- Proving `unsafe` code is sound. That needs Miri or review.
- Tests, examples, benches, non-default features, other targets. `unwrap` in tests is
  normal; `--all-features` does not compile for every crate.

## 3. Solution (Required)

### 3.1 Overview

Three rules turn on lints. The profile is the fixed set of lints these three rules turn
on. Each enabled rule runs Clippy once with only its own lints (rules cannot share a run
today; Open Question 1). [DES-0001](../accepted/DES-0001-cli-config-and-check-model.md)
then applies levels and exceptions.

| Rule | Lints | Reports | Default level |
|---|---|---|---|
| `code.unsafe` | `unsafe_code` (rustc) | Any `unsafe`. | `deny` |
| `code.safety-comments` | `clippy::undocumented_unsafe_blocks`, `clippy::missing_safety_doc`, `unsafe_op_in_unsafe_fn` (rustc) | `unsafe` block without `// SAFETY:`; public `unsafe fn` without a `# Safety` doc; unsafe operation in an `unsafe fn` without an `unsafe` block. | `deny` |
| `code.idioms` | Groups below | Common AI habits: panics, clones, shared state, types. | `warn` |

### 3.2 Detailed design (Required)

`code.idioms` has one boolean parameter per group. All are `clippy::` lints. The list
changes only by a new design.

| Parameter | Default | Lints | Does not catch |
|---|---|---|---|
| `panics` | `true` | `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented` | Panics from indexing or arithmetic. |
| `clones` | `true` | `redundant_clone` (nursery, some false positives), `implicit_clone` | Most clones that a borrow could replace. |
| `shared-state` | `true` | `rc_mutex`, `mutex_atomic`, `mutex_integer`, `arc_with_non_send_sync`, `await_holding_lock` | Needless or nested `Arc<Mutex>`; finds lock misuse only. |
| `types` | `false` | `large_enum_variant`, `type_complexity`, `too_many_arguments`, `fn_params_excessive_bools`, `struct_excessive_bools`, `result_unit_err` | Duplicate types, types that are hard to extend. |
| `allow-reasons` | `false` | `allow_attributes_without_reason` | Whether the reason is true. Needs Rust 1.81. |

Six of these are on in Clippy by default; the group decides only whether Foundry reports
them. The `unsafe` policy per crate uses DES-0001 exceptions:

```toml
[[exceptions]]
rule = "code.unsafe"
path = "crates/ffi/**"
reason = "FFI bindings to libfoo"
```

#### Running Clippy

- Run `$CARGO clippy --version` (`$CARGO` as in DES-0001 R-002), then
  `$CARGO clippy --workspace --message-format=json -- --cap-lints warn -W <lint> ...`, with
  one `-W` for each enabled lint of the rule, sorted by name. `code.unsafe` uses
  `--force-warn unsafe_code`, so `#[allow(unsafe_code)]` cannot hide `unsafe`.
- Run in the workspace root; paths are made root-relative first. No `--all-targets`, no
  feature flags: default features, host target.
- Environment passed through, plus `CARGO_TERM_COLOR=never`. Output is captured.

#### Mapping

| Clippy output | Result |
|---|---|
| Warning for a lint of the running rule | One problem (below). |
| Warning for any other lint | Ignored. |
| Any error-level message, or a non-zero exit | Rule is `error`: "Clippy did not lint all crates"; help: run `cargo check`. |
| Clippy missing, cannot start, crashes, bad JSON, or `unknown lint` for a profile lint | `error`, with install or minimum-toolchain help. |

Each problem has:

- Message: lint name and Clippy's message, for example ``clippy::unwrap_used: used
  `unwrap()` on an `Option` value``.
- Location: the first span inside the root, from the primary span up the macro expansion
  chain (the call site). If none, no file, and it cannot be excepted.
- Help: Clippy's help, else ``run `cargo clippy --explain <lint>` ``.
- Output: Clippy's rendered text.

`explain` for each rule lists its lints and these limits:

- It compiles project code, including build scripts and proc macros.
- In-code `#[allow]` turns a lint off, except `unsafe_code`. `[lints]` does not.
- Tests, examples, benches, non-default features and other targets are not linted.
- A pass does not mean the code is sound or idiomatic.

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | Each enabled `code.*` rule MUST run Clippy once per `check`, with the command in 3.2 and exactly its own enabled lints. | One known command; fits today's `Rule` model. | T-001 |
| R-002 | `code.idioms` with every group off MUST pass without running Clippy. | No cost when off. | T-007 |
| R-003 | Each Clippy message for a lint of the running rule MUST become one problem with lint name, root-relative file and line, help and rendered output. | Clear, fixable feedback (G3). | T-002 |
| R-004 | Messages for other lints MUST NOT become problems. | The rule reports only what it turned on. | T-003 |
| R-005 | An error-level message, a non-zero exit, missing Clippy, start failure, crash, bad JSON or unknown profile lint MUST make the rule `error` with a reason. | Unfinished never passes (DES-0001 R-014). | T-004, T-005 |
| R-006 | `code.unsafe` MUST report every `unsafe` use found by `unsafe_code`, also where in-code `allow` or `expect` turns it off. | Policy lives only in visible exceptions. | T-006, T-009 |
| R-007 | `code.safety-comments` MUST report every finding of its lints, also in paths excepted from `code.unsafe`. | Allowed `unsafe` is still explained. | T-006 |
| R-008 | Each `code.idioms` group parameter MUST turn on or off exactly its group's lints, with the defaults in 3.2. | Predictable profile. | T-007 |
| R-009 | Problems MUST be sorted by file, line and lint, with duplicates (same file, line, lint and message) removed. | Same output every time (DES-0001 R-025). | T-008 |
| R-010 | Foundry MUST NOT pass flags that turn on a lint that in-code attributes turn off, except `--force-warn unsafe_code`. | In-code `#[allow]` keeps working for other lints. | T-009 |
| R-011 | Foundry MUST NOT print Clippy output while it runs. | JSON output stays valid. | T-010 |
| R-012 | `explain` for each `code.*` rule MUST list its lints and the limits in 3.2. | No false promises (principle 11). | T-011 |
| R-013 | A problem's location MUST be the first span inside the root along the macro expansion chain. | `unsafe` from a macro can still be excepted. | T-012 |

### 3.4 Compatibility and migration

- New rules; no config change for current users.
- **Deviation from DES-0001.** New rules default to `deny`, but `code.idioms` defaults to
  `warn`: a project can have hundreds of `unwrap` calls, and the evidence is weak. The
  `unsafe` rules are `deny`, so a project with `unsafe` fails until it adds exceptions.
- Clippy is now required by default. Without it (for example rustup's minimal profile in
  CI) the `deny` rules are `error` and a zero-config `check` exits 1. See Open Question 3.
- Cost: up to three Clippy passes over workspace members per `check`. Each pass has other
  flags, so Cargo lints the members again each time, and again after the project's own
  `cargo clippy`. To be measured (Section 8).
- `-W` overrides `[lints]` for a profile lint. DES-0003 reports the other ways to turn a
  lint off: new `#[allow]` (`integrity.suppressions`, `warn`), new exceptions or changed
  parameters (`integrity.foundry-policy`, `deny`). `clippy.toml` sets `types` limits and
  is a DES-0003 gate file.
- New Clippy versions can change findings. Pin the toolchain with `rust-toolchain.toml`.

### 3.5 Security and risk

| Risk | Mitigation |
|---|---|
| Clippy compiles project code (build scripts, proc macros). | Same as running cargo; `explain` says so. |
| An agent adds `#[allow(clippy::unwrap_used)]`. | DES-0003 flags new `#[allow]`. `allow(unsafe_code)` has no effect. |
| A broad exception (`path = "**"`) allows `unsafe` everywhere. | Shown in every report; policy edits reviewed (principle 8, DES-0003). |
| `unsafe` behind a non-default feature or `cfg(windows)`. | Not linted; stated in `explain`. |
| Too much noise, so the rules get turned off. | `code.idioms` at `warn`; groups can be turned off one by one. |

## 4. Alternatives Considered (Required)

### 4.1 Do nothing: document `[workspace.lints]` and `cargo clippy -D warnings`

- **Description:** Publish the lint list; projects copy it into `Cargo.toml`.
- **Pros:** No code. Uses Clippy alone.
- **Cons:** No path-scoped exceptions with reasons. Findings not in the report. No
  `deny`/`warn` split per group. `#![allow(unsafe_code)]` still hides `unsafe`.
- **Why rejected:** Those losses. We may still publish the list in the docs. A variant,
  where `cargo foundry` writes the list into `[workspace.lints]`, also changes project
  settings (G5) and mixes policy with dependencies (DES-0001 4.4).

### 4.2 Own analysis (for example with `syn`)

- **Description:** Detect the habits with Foundry's own parser.
- **Why rejected:** Clippy already does this, with type information (principle 4).

### 4.3 cargo-geiger for `unsafe`

- **Description:** Use `cargo geiger` to find and count `unsafe`.
- **Why rejected:** Counts per crate. No locations, no policy with reasons, no
  `// SAFETY:` check.

### 4.4 Require `#![forbid(unsafe_code)]` per crate, checked by Foundry

- **Description:** Every crate root without an exception must have `#![forbid(unsafe_code)]`.
- **Pros:** The compiler enforces it; an inner `#[allow]` cannot undo it. The policy is
  in the code (principle 2).
- **Cons:** Foundry must parse crate roots. Exceptions are per crate, not per path. Every
  crate must be edited.
- **Why rejected:** `--force-warn unsafe_code` gives the same guarantee with no edits.

## 5. Testing (Required)

T-002, T-003, T-004, T-006 and T-009 use real Clippy on fixture workspaces, with the
toolchain pinned by `rust-toolchain.toml`. The others use a fake `cargo` in `$CARGO`.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | Command | All rules on, `clones = false`; fake cargo logs calls and cwd. | One `clippy` call per rule, in the root; `--cap-lints warn`; only its lints, sorted; `--force-warn unsafe_code` only for `code.unsafe`; no `--all-targets` or feature flags. | R-001 |
| T-002 | Mapping | Fixture with one `unwrap`. | One `code.idioms` problem: lint name, file, line, help, output. | R-003 |
| T-003 | Other lints | `x == x` (deny-level `eq_op`) in crate `a`; `unwrap` in `b`, which depends on `a`. | `b`'s `unwrap` reported; no `eq_op` problem; rule not `error`. | R-004 |
| T-004 | Compile error | Fixture with a type error; fake cargo that exits 101 with no error message. | Rule `error` both times, "Clippy did not lint all crates". | R-005 |
| T-005 | Tool failures | Fake cargo: no Clippy, cannot start, crash, bad JSON, `unknown lint`. | `error` with reason each time; install or toolchain help. | R-005 |
| T-006 | `unsafe` policy | `unsafe` in `crates/app` and `crates/ffi`; exception for `crates/ffi/**`; one block in `ffi` without `// SAFETY:`. | `code.unsafe`: `app` fails, `ffi` excepted. `code.safety-comments`: `ffi` block fails. | R-006, R-007 |
| T-007 | Groups | Each group on and off in turn; then all off. | Only that group's lints passed and reported. All off: passes, no `clippy` call. | R-002, R-008 |
| T-008 | Order | Same finding in lib and bin target; findings in two files. | Sorted; no duplicate; byte-identical over runs. | R-009 |
| T-009 | In-code allow | `#[allow(clippy::unwrap_used)]` on an `unwrap`; `#![allow(unsafe_code)]` in `crates/app`. | No `unwrap` problem. `code.unsafe` still fails for `app`. No other override flag. | R-006, R-010 |
| T-010 | Quiet run | `--format json` with findings. | stdout is one JSON document; no Clippy text outside `output`. | R-011 |
| T-011 | `explain` | Each `code.*` rule. | Lints and all four limits listed. | R-012 |
| T-012 | Macro span | Fake JSON: primary span in a registry macro, call site in `crates/app/src/lib.rs`; then no span inside the root. | Location is the call site; second problem has no file and is not excepted. | R-013 |

## 7. Open Questions

1. One shared Clippy run needs engine or `CheckContext` support (a `Rule` sees only
   `root`, `cargo` and `params`). Add it to the shared DES-0001 amendment list. — maintainers
2. Default levels: `code.idioms` deviates from DES-0001 (3.4). Decide once, for DES-0003
   to DES-0006, whether a design may set its own defaults. — maintainers
3. Should a rule return `not-run` when its tool is missing (as in DES-0004)? — maintainers
4. Should profile lints set in `[lints]` be skipped, so `Cargo.toml` wins? — maintainers
5. Which groups help on agent-written Rust PRs? Measure before keeping them on by default
   (principle 12). — maintainers

## 8. Decision (Required)

- **Outcome:**
- **Date:**
- **Decided by:**
- **Rationale:**
- **Conditions / follow-ups:** Measure the cost of the Clippy runs (3.4) before acceptance.
