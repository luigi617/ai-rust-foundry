# DES-0004: Suppression rules

| Field | Value |
|---|---|
| Author(s) | AI-Rust-Foundry maintainers |
| Created | 2026-12-01 |
| Supersedes | — |
| Superseded by | — |
| Amends | — |
| Amended by | — |

## 1. Background / Context (Required)

Rust code can turn off its own checks with attributes:

- `#[allow(lint)]` and `#![allow(lint)]` turn a compiler or Clippy lint off.
- `#[expect(lint)]` does the same, and warns when the lint no longer fires (Rust 1.81).
- `#[ignore]` makes `cargo test` skip a test. The run still passes.
- `#[cfg_attr(condition, ...)]` applies any of these only when the condition holds.

[DES-0001](DES-0001-cli-config-and-check-model.md) has a visible way to accept a
problem: an exception in `foundry.toml`, with a path and a reason, shown in every report.
[DES-0002](DES-0002-policy-diff.md) reports new exceptions in review.
[DES-0003](DES-0003-comment-rules.md) finds comments with a Rust lexer, a tool that splits
source text into tokens as rustc does.

Agents weaken checks to pass:

- **Measured, on a benchmark.** On tasks whose tests contradict the spec, models "passed"
  50–76% of the time by cheating. Claude models mostly edited the tests
  ([ImpossibleBench, 2025](https://arxiv.org/abs/2510.20270)).
- **One report.** An agent skipped six tests although the project's instructions banned
  it ([claude-code #45550](https://github.com/anthropics/claude-code/issues/45550)).
- **One report.** An agent added `# noqa` although the instructions banned it
  ([claude-code #7083](https://github.com/anthropics/claude-code/issues/7083)).
- **Counterevidence.** In 114K merged Java PRs, agent PRs changed and deleted tests less
  often than human PRs, so review catches much of it
  ([Milanese et al., 2026](https://arxiv.org/abs/2610.35297)).

We found no report of agents adding `#[allow]` in Rust. The case rests on keeping
exceptions visible, not on a measured rate.

## 2. Problem Definition (Required)

An attribute in the code turns a check off where nobody looks. It is one line in a large
diff, it has no required reason, and no report lists it. `cargo clippy` and `cargo test`
then pass, and the agent reports success. Reviewers must spot each one by hand, and an
instruction not to add them is ignored.

AI-Rust-Foundry already has the visible kind of exception. An attribute in the code
bypasses it.

### 2.1 Goals (Required)

- Every lint suppression and every ignored test in the code is reported.
- One that must stay is kept with a `foundry.toml` exception and a reason.
- Same result on every machine, for every target and feature; no build needed.

### 2.2 Non-goals

- Lint levels in `Cargo.toml` `[lints]`, `clippy.toml` or `RUSTFLAGS`. They are config,
  not code.
- Deleted tests, tests turned off with `#[cfg]`, and weakened assertions. They need a
  diff or the meaning of the code.
- `ignore` code blocks in doc comments. They need a Markdown parser.
- `#[rustfmt::skip]`. Skipped formatting hides no bug.
- Attributes that a procedural macro or build script creates. Only source text is
  checked.

## 3. Solution (Required)

### 3.1 Overview

Two new rules, both default level `deny`:

| Rule | Reports |
|---|---|
| `suppressions.lints` | Each `allow` or `expect` attribute. |
| `suppressions.ignored-tests` | Each `ignore` attribute. |

Neither rule has a parameter.

```
FAIL   suppressions.lints  (deny)  1 violation
  deny: `allow(clippy::too_many_arguments)` turns off lints
    --> crates/app/src/render.rs:41
    help: Fix what the lint reports, then remove the attribute. If it must stay, add an exception with a reason in `foundry.toml`.
```

A suppression that must stay keeps its attribute and gets an exception:

```toml
[[exceptions]]
rule = "suppressions.lints"
path = "crates/app/src/render.rs"
reason = "The builder API needs every option; see #40."
```

### 3.2 Detailed design (Required)

#### Files and tokens

- Files are chosen as in DES-0003, section 3.2, "Files".
- A file that is not valid UTF-8 is one problem at that file, as in DES-0003.
- Files are split into tokens with the same Rust lexer as DES-0003. So text in strings,
  comments and doc comments is never an attribute.

#### Attributes

- An attribute is `#`, an optional `!`, then `[`, up to its matching `]`. Whitespace and
  comments between tokens are skipped.
- Its name is the path before the first `(`, `=` or `]`.
- A lint suppression is an attribute named `allow` or `expect`.
- An ignored test is an attribute named `ignore`, with or without a reason.
- A suppression is a lint suppression or an ignored test.
- In `cfg_attr`, the first argument is the condition. Every other argument is an
  attribute and is checked the same way, also when nested. The condition is not checked.
- Any other name is not reported. That includes `warn`, `deny`, `forbid`, `test`, `cfg`
  and paths such as `foo::allow`.

Attributes are found anywhere in the file, including in `macro_rules!` bodies. A macro
that writes `#[allow]` turns lints off wherever it is used.

#### Problems

- One problem per suppression, at the file and the line of the outer attribute's `#`.
- An attribute is shown as its source text from its name to its end, with each run of
  whitespace replaced by one space. For example `allow(dead_code)`.
- `suppressions.lints` message: `` `TEXT` turns off lints ``.
  Help: "Fix what the lint reports, then remove the attribute. If it must stay, add an
  exception with a reason in `foundry.toml`."
- `suppressions.ignored-tests` message: `` `TEXT` skips a test ``.
  Help: "Fix the test, then remove the attribute. If it must stay, add an exception with
  a reason in `foundry.toml`."

Example: `#[cfg_attr(test, allow(x), ignore)]` gives two problems:
`` `allow(x)` turns off lints `` and `` `ignore` skips a test ``.

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | Both rules MUST check the files that DES-0003 R-001 names. | The same project code for every rule. | T-001 |
| R-002 | Both rules MUST find attributes with a Rust lexer. Text in strings, comments and doc comments MUST NOT count. | No false problems from text. | T-001 |
| R-003 | `suppressions.lints` MUST report each `allow` and `expect` attribute, outer or inner, at its file and the line of its `#`. | Every lint suppression is visible. | T-002 |
| R-004 | `suppressions.ignored-tests` MUST report each `ignore` attribute, with or without a reason, at its file and the line of its `#`. | Every skipped test is visible. | T-003 |
| R-005 | Both rules MUST check every attribute inside `cfg_attr`, at any depth, whatever the condition. | One result for every target and feature. | T-004 |
| R-006 | Both rules MUST NOT report any other attribute. | Only checks that are turned off. | T-005 |
| R-007 | Each problem MUST have the message and help of Section 3.2. | Says what is wrong and how to fix it. | T-002, T-003 |
| R-008 | A file that is not valid UTF-8 MUST give one problem at that file. | An exception can cover it. | T-006 |
| R-009 | Both rules MUST default to `deny`. | DES-0001 default for new rules. | T-007 |

### 3.4 Compatibility and migration

- New rules at `deny`. A project with suppressions fails `check` after upgrading. It
  removes them, adds exceptions, or sets a rule to `warn` or `allow` (DES-0001).
- This repository has no suppressions today.
- No new dependency. The lexer from DES-0003 is reused.

### 3.5 Security and risk

- **An exception covers a whole path.** A new suppression in an excepted file is not
  reported. Point each exception at one file. Excepted problems are still shown in the
  report.
- **An exception outlives its suppression.** When the attribute is removed, the exception
  is listed as unused (DES-0001).
- **A rule is lowered or an exception added to pass.** That is a policy change.
  DES-0002 `policy-diff` reports it.
- **Suppressions outside the code.** `[lints]`, `RUSTFLAGS` and `#[cfg]` on tests are not
  checked. See Non-goals.

## 4. Alternatives Considered (Required)

### 4.1 Do nothing: instructions and review

- **Description:** Ask agents not to add suppressions, and catch them in review.
- **Why rejected:** Agents ignore such instructions (Section 1), and reviewers must find
  one-line attributes by hand.

### 4.2 Use an existing tool: Clippy

- **Description:** Turn on Clippy's `allow_attributes` and
  `allow_attributes_without_reason` lints.
- **Why rejected:**
  - They miss `#[ignore]`, and `allow_attributes` misses `#[expect]`.
  - Clippy sees only code built for the current target and features, so
    `#[cfg_attr(windows, allow(x))]` is missed on Linux.
  - They are set in the same `[lints]` config that an agent can weaken.
  - A reason stays in the code, not in one reviewed list.

### 4.3 Use an existing tool: Discipline

- **Description:** [Discipline](https://github.com/orieg/discipline) blocks newly added
  suppressions and ignored tests in a diff.
- **Why rejected:** It checks only what a diff adds, so suppressions already in the code
  are never listed. It is a second gate, with its own config and its own way to allow a
  finding, beside `foundry.toml`.

### 4.4 Count with a regular expression

- **Description:** Search for `#[allow(` and `#[ignore`.
- **Why rejected:** Wrong for text in strings and comments, for attributes over several
  lines, and for nested `cfg_attr`.

### 4.5 Parse files with `syn`

- **Description:** Use a full Rust parser and read attributes from the syntax tree.
- **Why rejected:** A new dependency. It fails on code it cannot parse, and it does not
  look inside `macro_rules!` bodies. Attributes are a simple token pattern, and the lexer
  is already used.

### 4.6 One rule for both

- **Description:** One rule for lint suppressions and ignored tests.
- **Why rejected:** They are separate decisions. A project may accept skipped slow tests
  but no lint suppressions, and levels are set per rule.

## 5. Testing (Required)

Tests run the built binary on temporary workspaces with `.rs` files written for each case.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | Files and text | `#[allow(x)]` and `#[ignore]` in `src/a.rs` and `target/b.rs`; the same text in a string, a raw string, a comment and a `///` example. | One problem per rule, in `src/a.rs` only. | R-001, R-002 |
| T-002 | Lint suppressions | `#![allow(dead_code)]` on line 1; `#[allow(unused, clippy::foo)]` on line 3; `#[expect(dead_code)]` on line 5; an `allow` over lines 7–9. | Problems at lines 1, 3, 5 and 7, with the messages and help of Section 3.2; line 7 shows its text on one line. | R-003, R-007 |
| T-003 | Ignored tests | `#[ignore]` on line 2 and `#[ignore = "slow"]` on line 6, each on a `#[test]`. | Problems at lines 2 and 6, with the messages and help of Section 3.2. | R-004, R-007 |
| T-004 | `cfg_attr` | `cfg_attr(test, allow(x))`; `cfg_attr(all(unix, test), ignore)`; `cfg_attr(a, cfg_attr(b, expect(y)))`; `cfg_attr(windows, allow(x), ignore)`. | `suppressions.lints`: 3 problems. `suppressions.ignored-tests`: 2 problems. | R-005 |
| T-005 | Other attributes | `warn(x)`, `deny(x)`, `#![forbid(unsafe_code)]`, `test`, `should_panic`, `cfg(test)`, `rustfmt::skip`, `foo::allow(x)`, `cfg_attr(test, derive(Debug))`. | No problems. | R-006 |
| T-006 | Not UTF-8 | One `.rs` file with invalid bytes. | One problem per rule at that file. | R-008 |
| T-007 | Defaults and exceptions | No `foundry.toml`, one `#[allow(x)]` and one `#[ignore]`. Then an exception per rule for that file. | Both rules `deny` and `failed`, exit 1. Then both `passed`, with each problem shown with its reason. | R-009 |

## 6. FAQ

**Q: Why is `#[expect]` reported? It warns when it is no longer needed.**

A: It still turns the lint off where it fires. Whether the code should be fixed instead is
the decision that needs review.

**Q: Why report a suppression that already has `reason = "..."`?**

A: That reason is in the code, where no report lists it. A `foundry.toml` exception has a
reason too, and every report shows it.

**Q: DES-0002 points to Discipline for `#[allow]`. Why a rule now?**

A: That non-goal keeps `policy-diff` to `foundry.toml`. These rules check the code itself,
and list suppressions that are already there. Discipline still helps on diffs.

**Q: Is an exception for the attribute or for the lint?**

A: For the attribute. The attribute stays, so the lint stays off. The report shows why.

## 7. Open Questions

- Should a project be able to accept some lints everywhere, for example
  `clippy::module_name_repetitions`? DES-0001 parameters cannot hold a list, so this needs
  an amendment to DES-0001. — maintainers
