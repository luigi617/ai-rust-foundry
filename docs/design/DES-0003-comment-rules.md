# DES-0003: Comment rules

| Field | Value |
|---|---|
| Author(s) | AI-Rust-Foundry maintainers |
| Created | 2026-12-01 |
| Supersedes | — |
| Superseded by | — |
| Amends | — |
| Amended by | — |

## 1. Background / Context (Required)

[DES-0001](DES-0001-cli-config-and-check-model.md) defines rules, levels, parameters and
exceptions, but AI-Rust-Foundry ships no rule yet. This design adds the first two
built-in rules. Both are about code comments.

Rust has two kinds of comments:

- **Doc comments:** `///`, `//!`, `/** */` and `/*! */`. Rustdoc publishes them.
- **Code comments:** every other `//` and `/* */` comment. Only people reading the source
  see them.

We found no study that measures the effect of long code comments. These rules are a
style choice: short comments, and code that explains itself.

## 2. Problem Definition (Required)

Code comments often narrate the code, repeat what names already say, or describe the
whole file at its top. Agents write them as readily as people do. Long comments are slow to read and go out of date
when the code changes, because no compiler checks them. Reviewers ask for shorter
comments by hand, again and again. Neither rustc, Clippy nor rustfmt can limit them.

### 2.1 Goals (Required)

- Every code comment is at most 3 lines, and a project can change the limit.
- No code comment explains the file at its top.
- Doc comments are not limited.
- Same result on every machine; no build needed.

### 2.2 Non-goals

- Judging what a comment says. Only its size and place are checked, so any code
  comment at the top is reported, not only one that explains the file.
- Doc comments. Rustdoc and Clippy cover them.
- Commented-out code as its own case. It is a code comment, so the limit applies.
- Files other than `.rs`.

## 3. Solution (Required)

### 3.1 Overview

Two new rules, both default level `deny`:

| Rule | Reports | Parameter |
|---|---|---|
| `comments.max-lines` | A code comment longer than `limit` lines. | `limit`, integer, default `3` |
| `comments.file-header` | A code comment at the top of a file. | none |

```toml
[rules]
"comments.max-lines" = { level = "deny", limit = 3 }
```

```
FAIL   comments.max-lines  (deny)  1 violation
  deny: comment has 5 lines; the limit is 3
    --> crates/app/src/parser.rs:14
    help: Say it in 3 lines or fewer, or let the code say it: a clearer name or a smaller function.
```

### 3.2 Detailed design (Required)

#### Files

- Every `.rs` file under the workspace root, in path order.
- Skipped: `<root>/target/`, and folders whose name starts with `.`. Symbolic links are
  not followed. A build folder elsewhere under the root needs an exception.
- Generated or vendored files are excluded with DES-0001 exceptions, for example
  `path = "vendor/**"`.
- A file that is not valid UTF-8 is one problem at that file, so an exception can cover
  it.

#### Finding comments

- Files are split into tokens with a Rust lexer, as rustc does. So `//` inside a string,
  a raw string or a char is not a comment, and nested `/* */` comments are one comment.
- Doc and code comments follow rustc. For example `////` is a code comment.

#### Counting lines

- A block comment covers every line from its first to its last line.
- Comments that each start on their own line, on consecutive lines, form one comment.
  A blank line, code or a doc comment ends it.
- A comment that starts after code on the same line is its own comment.

#### `comments.max-lines`

- One problem per comment longer than `limit`, at the file and the comment's first line.
- Message: `comment has N lines; the limit is L`.
- Help: "Say it in L lines or fewer, or let the code say it: a clearer name or a
  smaller function."
- `limit` below 1 makes the rule `error`, because no comment could pass.

#### `comments.file-header`

- The top of a file is everything before the first token that is not a comment. Doc
  comments also end it.
- Each code comment there is one problem, at the file and the comment's first line.
- Message: `comment at the top of the file`.
- Help: "Remove it. If it documents the module, make it a `//!` doc comment."
- A long header comment is reported by both rules. Removing it fixes both.

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | Both rules MUST check every `.rs` file under the root, except `<root>/target/` and folders whose name starts with `.`, and MUST NOT follow symbolic links. | All project code, never build output. | T-001 |
| R-002 | Both rules MUST find comments with a Rust lexer. Text in strings, raw strings and chars MUST NOT count as comments. | No false problems from string contents. | T-002 |
| R-003 | Doc comments MUST NOT be reported by either rule. | Doc comments are not limited. | T-003 |
| R-004 | Lines MUST be counted as in Section 3.2, "Counting lines". | Same count in every implementation. | T-004 |
| R-005 | `comments.max-lines` MUST report each code comment longer than `limit` lines, at its file and first line. | Short comments. | T-005 |
| R-006 | `limit` MUST default to 3. A `limit` below 1 MUST make `comments.max-lines` `error`. | The chosen style; no rule that nothing can pass. | T-006 |
| R-007 | `comments.file-header` MUST report each code comment before the first token that is not a comment, at its file and first line. | No comment explains the file. | T-007 |
| R-008 | A file that is not valid UTF-8 MUST give one problem at that file. | An exception can cover it. | T-008 |
| R-009 | Both rules MUST default to `deny`. | DES-0001 default for new rules. | T-009 |

### 3.4 Compatibility and migration

- New rules at `deny`. A project with long comments fails `check` after upgrading. It
  fixes the comments, adds exceptions, or sets a rule to `warn` or `allow` (DES-0001).
- This repository fails today. Its comments are fixed in the implementation change.
- `foundry-core` gains a Rust lexer dependency.

### 3.5 Security and risk

- **A long comment is split by a blank line.** That gives two comments that each pass.
  Review catches it.
- **`limit` is raised to pass.** That is a policy change; DES-0002 `policy-diff` reports
  it.
- **The lexer differs from rustc on new syntax.** Use the lexer rust-analyzer maintains,
  which tracks rustc.
- **License headers.** A `// SPDX-License-Identifier:` line at the top is reported.
  Projects that need one set `comments.file-header` to `allow`.

## 4. Alternatives Considered (Required)

### 4.1 Do nothing: review and instructions

- **Description:** Ask for short comments in `AGENTS.md` and in review.
- **Why rejected:** Agents do not always follow instructions, and reviewers repeat the
  same request.

### 4.2 Use an existing tool: Clippy or rustfmt

- **Description:** Configure a lint or a format option.
- **Why rejected:** No Clippy lint limits code comments. rustfmt can wrap comments, but
  not limit them.

### 4.3 Count with a regular expression

- **Description:** Match lines that start with `//`.
- **Why rejected:** Wrong for `//` inside strings and for nested `/* */` comments.

### 4.4 Limit doc comments too

- **Description:** One limit for every comment.
- **Why rejected:** Doc comments need room for `# Errors`, `# Safety` and examples.

## 5. Testing (Required)

Tests run the built binary on temporary workspaces with `.rs` files written for each case.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | Files | Long comments in `src/a.rs`, `target/b.rs`, `.git/c.rs`, a nested `x/target/d.rs`, and a linked folder. | Problems for `src/a.rs` and `x/target/d.rs` only. | R-001 |
| T-002 | Strings | `"// a"` and `r#"/* b */"#` on 5 lines; `'/'` before `/`. | No problems. | R-002 |
| T-003 | Doc comments | 10 lines each of `///`, `//!`, `/** */`, `/*! */`. | No problems. | R-003 |
| T-004 | Counting | 4 `//` lines; 2 + blank + 2; a 4-line block; code with a trailing comment then 3 `//` lines; a 2-line block then 3 `//` lines; 3 `//` lines then a 2-line block; code then a block that ends 3 lines lower; 4 lines of `////`. | 4; two of 2; 4; 1 and 3; 5; 5; 4; 4. | R-004 |
| T-005 | Limit | A 3-line and a 4-line comment at line 7. | One problem, line 7, message and help as Section 3.2. | R-005 |
| T-006 | Parameter | No config; `limit = 5` with a 5-line comment; `limit = 0`. | Limit 3; no problem; `error`. | R-006 |
| T-007 | File header | `// about` before `use`; a header after `#![allow(x)]`; a header after `//!`; a comment after the first item. | First: problem at line 1. Others: no problem. | R-007 |
| T-008 | Not UTF-8 | One `.rs` file with invalid bytes; then an exception for it. | One problem at that file; then excepted. | R-008 |
| T-009 | Defaults | No `foundry.toml`; a long header comment. | Both rules `deny`, both report; exit 1. | R-009 |
