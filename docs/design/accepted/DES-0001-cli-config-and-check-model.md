# DES-0001: CLI, configuration and check model

| Field | Value |
|---|---|
| Status | Accepted |
| Author(s) | AI-Rust-Foundry maintainers |
| Created | 2026-11-30 |
| Supersedes | — |
| Superseded by | — |
| Amends | — |
| Amended by | — |

## 1. Background / Context (Required)

AI agents make code changes cheap to write but not cheaper to review. Agents miss a
project's unwritten rules, change more than asked, and weaken failing checks. Maintainers
either stop accepting outside contributions or spend ever more time on review until the
project is hard to maintain. Repositories and pull requests are easy to create; keeping a
repository healthy is not.

AI-Rust-Foundry adds a layer on top of existing Rust tools: project rules in one config file,
checked by one command, for people and AI agents alike. Every rule a machine checks is one
less thing a reviewer checks by hand.

## 2. Problem Definition (Required)

Existing tools check general things: formatting, common mistakes, passing tests. A
project's most important rules live in maintainers' heads or in comments nobody reads, and
were applied during code review:

- which parts of the code may depend on which;
- which behavior and public APIs must not change;
- which shortcuts are allowed, where, and why.

AI makes this worse:

- Agents do not know these rules, so they break them.
- Agents write workarounds instead of following the project's architecture.
- Agents write tests that match the code they just wrote, so the tests confirm its bugs.
- When a check fails, agents change the test or the check instead of the code.

A green CI run then says little, and the reviewer catches everything by hand.

Moving these rules into a machine check needs a place to write them and a result that can be
trusted. Today rules are spread across CI scripts and comments, a script typo can drop a
check, a tool that failed to start can look like a pass, and every tool prints results
differently.

This design defines no rule. It defines the base every rule needs:

1. where rules are written, and what a valid file is;
2. what "passed" means, and how an unfinished check is shown;
3. how exceptions are written and shown;
4. how people and programs read the result.

### 2.1 Goals (Required)

- One place to write rules, where a mistake is always an error.
- One command whose result can be trusted: an unfinished check never passes.
- Exceptions always have a reason and are always shown.

### 2.2 Non-goals

- Replacing rustfmt, Clippy or test runners.
- Defining any specific rule.

## 3. Solution (Required)

### 3.1 Overview

```
cargo foundry check
  1. find the workspace root          -- fails  --> exit 2
  2. load foundry.toml, or the default -- errors --> exit 2
  3. run enabled rules in rule-ID order
  4. apply exceptions
  5. decide each status and the overall result
  6. print the report                 --> exit 0 or 1
```

Two crates: `foundry-core` (config, rules, engine, output) and `cargo-foundry` (CLI).

### 3.2 Detailed design (Required)

#### Rule properties

Every rule is built in and has:

- an ID: stable `group.name`, lowercase (for example `example.no-todo`);
- a default level;
- parameters, if any: name, type and default value;
- an explanation, printed by `explain`.

#### Commands

```
cargo foundry check   [--format human|json] [--manifest-path PATH]
cargo foundry explain RULE-ID [--format human|json]
```

- Cargo commands run `$CARGO` if set and not empty, else `cargo` from `PATH`.
- The workspace root comes from `cargo locate-project --workspace`. Only
  `<root>/foundry.toml` is read.
- `check` runs enabled rules and prints a report. `foundry.toml` is optional: without it,
  `check` uses the default config (every rule at its default level, with default
  parameters, no exceptions).
- `explain` prints a rule's purpose, default level, parameters, fix, limits and example. It
  needs no workspace.
- Reports go to stdout; progress and usage errors to stderr.

#### Config file: `foundry.toml`

| Key | Meaning |
|---|---|
| `schema-version` | Required, must be `1`. |
| `[rules]` | Rule ID to a level, or to `{ level, ...parameters }`. |
| `[[exceptions]]` | `rule`, `path` (glob), `reason` (not blank). |

```toml
schema-version = 1

[rules]
"example.no-todo" = "deny"
"example.max-size" = { level = "warn", limit = 500 }

[[exceptions]]
rule = "example.no-todo"
path = "crates/legacy/**"
reason = "Migration tracked in #12"
```

Levels: `allow` (off), `warn` (shown, never fails), `deny` (fails the check). An unlisted
rule uses its default level.

Config errors:

- invalid TOML; `schema-version` missing or not `1`;
- unknown key or rule ID;
- level not `allow`, `warn` or `deny`;
- table entry without `level`; unknown or mistyped parameter;
- exception with a missing field, blank reason, or bad path (empty, starts with `/` or `./`,
  contains `..`, invalid glob).

All errors are reported in one run, each with file, line, column, key path (for example
`rules."example.max-size".level`) and message.

#### Exceptions

- `path` is a glob over the problem's file, relative to the root, with `/`. `*` stays in one
  folder; `**` spans folders.
- The first exception with the same rule and a matching path applies.
- An excepted problem is still shown, with its reason, and does not fail the rule.
- A problem with no file cannot be excepted.
- An exception that matched nothing is listed as unused.

#### Results

One result per enabled rule:

| Status | Meaning |
|---|---|
| `passed` | Ran; every problem found is excepted. |
| `failed` | Ran; at least one problem is not excepted. |
| `error` | Could not finish or crashed. Has a reason, and help when known. |
| `not-run` | Skipped on purpose. Never counted as passed. |

- A rule returns problems or an error; it cannot return "passed", so a broken rule cannot
  pass.
- A rule may add notes, which never change the status.
- `allow` rules get no result; they are listed as disabled.
- A problem has rule ID, level, message, and optional file and line, help and tool output.

#### Overall result and exit code

| Condition | Status | Exit |
|---|---|---|
| Bad arguments | — | 2 |
| No workspace, or config error (no rule runs) | `config-error` | 2 |
| A `deny` rule `failed` or `error` | `failed` | 1 |
| A rule `not-run` | `incomplete` | 0 |
| Otherwise | `passed` | 0 |

#### Output

Examples use made-up rules.

Human (default; may change between releases):

```
ERROR  example.external-tool  (deny)  could not run `some-tool`: not installed
  help: Install `some-tool` and run again.
  more: cargo foundry explain example.external-tool
FAIL   example.no-todo        (deny)  1 violation, 1 excepted
  deny: `TODO` comment left in code
    --> crates/app/src/main.rs:14
    help: finish the work or open an issue and remove the comment
  excepted: `TODO` comment left in code
    --> crates/legacy/src/lib.rs:9
    reason: Migration tracked in #12 (exception #0)
  more: cargo foundry explain example.no-todo
PASS   example.max-size       (warn)
disabled: (none)

Result: FAILED. deny: 1 failed, 1 error.
```

JSON (`--format json`; stable; one document on stdout):

```json
{
  "schema-version": 1,
  "status": "failed",
  "summary": { "passed": 1, "failed": 1, "error": 1, "not-run": 0 },
  "results": [
    {
      "rule": "example.no-todo", "level": "deny", "status": "failed",
      "error": null, "error-help": null, "notes": [],
      "diagnostics": [
        {
          "rule": "example.no-todo", "level": "deny",
          "message": "`TODO` comment left in code",
          "location": { "file": "crates/app/src/main.rs", "line": 14 },
          "help": "finish the work or open an issue and remove the comment",
          "output": null, "excepted": null
        }
      ]
    }
  ],
  "disabled": [],
  "unused-exceptions": []
}
```

The example shows one of the three results.

Config error: `{ "schema-version": 1, "status": "config-error", "errors": [ { "file",
"line", "column", "key", "message", "help" } ] }`.

`explain`: `{ "schema-version": 1, "rule", "default-level", "parameters": [ { "name",
"type", "default" } ], "purpose", "fix", "limits", "example" }`.

- Empty fields are `null`, not missing.
- Within schema version 1, fields may be added, never removed, renamed or redefined.
- Results are in rule-ID order. No timestamps, durations or absolute paths; only tool
  `output` may vary. Color only on a terminal without `NO_COLOR`.

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | `cargo foundry` MUST provide `check` and `explain`, and MUST exit 2 on invalid arguments. | A typo is never a result. | T-001 |
| R-002 | Cargo commands MUST run `$CARGO` if set and not empty, else `cargo` from `PATH`. | Use the user's toolchain. | T-002 |
| R-003 | `check` MUST use only `<root>/foundry.toml`. | Stray files never change the policy. | T-003 |
| R-004 | `check` MUST exit 2 when no workspace root is found. | No workspace, no policy. | T-004 |
| R-005 | Without `foundry.toml`, `check` MUST use the default config. | Works with no setup. | T-005 |
| R-006 | Every rule parameter MUST have a default value. | Every rule can run without config. | T-005 |
| R-007 | `explain` MUST print purpose, default level, parameters, fix, limits and example, in human or JSON form, and MUST exit 2 listing all IDs for an unknown ID. | Every problem is explained, for people and programs. | T-006 |
| R-008 | Validation MUST reject every config error in Section 3.2. | A mistake never disables a check. | T-007 |
| R-009 | Each config error MUST give file, key path and message, and line and column when known. | Easy to find. | T-007 |
| R-010 | Validation SHOULD report all errors in one run. | One fix pass. May stop after a TOML syntax error. | T-008 |
| R-011 | On a config error, `check` MUST NOT run any rule and MUST exit 2. | No half-applied policy. | T-009 |
| R-012 | An unlisted rule MUST run at its default level. | Predictable. | T-010 |
| R-013 | `check` MUST give one result per enabled rule, none for `allow` rules, and list `allow` rules as disabled. | Every rule's state is visible. | T-011 |
| R-014 | A rule that cannot finish or crashes MUST be `error` with a non-empty reason. | Unfinished never passes. | T-012 |
| R-015 | A `not-run` result MUST NOT be shown or counted as passed. | Skips stay visible. | T-013 |
| R-016 | Notes MUST NOT change status or exit code. | Information is not a violation. | T-014 |
| R-017 | An excepted problem MUST be shown with the first matching exception's reason, and MUST NOT fail the rule. | Exceptions are visible. | T-015 |
| R-018 | A problem with no file MUST NOT be excepted. | A path cannot cover a workspace-wide failure. | T-016 |
| R-019 | Unmatched exceptions MUST be listed as unused and MUST NOT change the exit code. | Stale exceptions get removed. | T-017 |
| R-020 | Problem paths MUST be root-relative with `/`, and lines MUST start at 1. | Same on every machine. | T-018 |
| R-021 | `check` MUST exit 1 when a `deny` rule is `failed` or `error`, else 0 for a valid config. | Only required checks block. | T-012, T-019 |
| R-022 | A `warn` rule's problems or error MUST be shown and MUST NOT change the exit code. | Useful without blocking. | T-019 |
| R-023 | `check` and `explain` MUST accept `--format human|json`; with `json` they MUST print exactly one document with `"schema-version": 1` and the Section 3.2 fields, for every run past argument parsing. | Programs can always read the output. | T-006, T-020 |
| R-024 | Within schema version 1, JSON fields MUST NOT be removed, renamed or redefined. | Readers keep working. | T-021 |
| R-025 | Same inputs MUST give byte-identical output, apart from tool `output`. | Local and CI match. | T-022 |
| R-026 | Human output MUST NOT contain color codes off a terminal or with `NO_COLOR`. | Plain logs. | T-022 |
| R-027 | Human output SHOULD end each non-passed result with `more: cargo foundry explain RULE-ID`. | Points to the fix. May omit when already shown. | T-023 |

### 3.4 Compatibility and migration

- New tool; nothing to migrate.
- A new config format needs a new `schema-version` and a migration design; unknown versions
  are rejected.
- JSON may gain fields in version 1; readers ignore unknown fields.
- Rule IDs never change.
- New rules default to `deny`. Upgrading can therefore fail CI until new problems are fixed
  or the rule is set to `warn` or `allow`.

### 3.5 Security and risk

| Risk | Mitigation |
|---|---|
| A check is turned off in `foundry.toml`. | Strict validation; disabled rules and exceptions always shown. |
| A crash or missing tool looks like a pass. | Rules cannot return "passed"; failures to run are `error`. |
| A rule runs project code (tests, build scripts). | Same trust as running it directly; sandbox untrusted code. |
| Green is taken as proof of correctness. | `explain` states each rule's limits. |

## 4. Alternatives Considered (Required)

### 4.1 Do nothing

- **Description:** Keep hand-written CI scripts.
- **Why rejected:** The problems in Section 2 stay unsolved.

### 4.2 Use an existing tool: CI scripts, `just`, `cargo-make`, `cargo xtask`

- **Description:** Define checks as tasks; rely on exit codes.
- **Why rejected:** They run commands, not rules: no levels, no reasoned exceptions, no
  shared output; a missing tool can pass; an edit can silently drop a step.

### 4.3 Use an existing tool: `cargo-deny`

- **Description:** Build on `cargo-deny`'s strict config and single command.
- **Why rejected:** Dependency checks only; its config and output cannot hold other rules.

### 4.4 Config inside `Cargo.toml`

- **Description:** Use `[workspace.metadata.foundry]`.
- **Why rejected:** Policy edits would mix with dependency edits and be harder to review.

### 4.5 Lenient config

- **Description:** Warn on unknown keys and rule IDs.
- **Why rejected:** A typo would silently weaken the policy.

## 5. Testing (Required)

Tests run the built binary in a temporary Cargo workspace with test-only rules that can
pass, report a problem (with or without a file), fail to run, crash, or add a note. A fake `cargo` in `$CARGO` logs its calls.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | Bad arguments | Unknown subcommand; `check --format xml`. | Exit 2, usage on stderr, empty stdout. | R-001 |
| T-002 | Which cargo | `check` with `$CARGO` set, unset, empty. | The selected cargo is called. | R-002 |
| T-003 | Root config only | Valid root `foundry.toml`, broken one in a member; `check` from the member. | Root file used; member file ignored. | R-003 |
| T-004 | No workspace | `check` in an empty folder. | Exit 2, "no Cargo workspace found". | R-004 |
| T-005 | No config | `check` without `foundry.toml`, then with only `schema-version = 1`. | Same results: every rule at its default level with default parameters. | R-005, R-006 |
| T-006 | `explain` | Each rule in human and JSON form, then an unknown ID. | All parts, exit 0; JSON parses with all fields; unknown: exit 2 with all IDs. | R-007 |
| T-007 | Config errors | One run per config error case. | Exit 2 with file, key path, line, column, message. | R-008, R-009 |
| T-008 | All errors at once | Unknown rule, bad level, exception without reason. | All three reported. | R-010 |
| T-009 | Error stops the run | Config error plus a rule that would report; JSON. | Exit 2, `config-error`, no rule ran. | R-011 |
| T-010 | Default levels | Only `schema-version`. | Each rule at its default. | R-012 |
| T-011 | Enabled and disabled | Two `deny`, one `warn`, two `allow`. | Three results; two disabled. | R-013 |
| T-012 | Rule error | A `deny` rule that fails to run; one that crashes. | Both `error` with reason; exit 1. | R-014, R-021 |
| T-013 | Not run | Skip one rule; others pass. | `not-run`, not counted as passed; `incomplete`. | R-015 |
| T-014 | Note | No problems, one note. | `passed`, note shown, exit 0. | R-016 |
| T-015 | Exception applied | Problem in `crates/legacy/src/lib.rs`; two exceptions match. | Excepted with first reason; `passed`; second unused. | R-017 |
| T-016 | No file, no exception | Problem without file; exception `path = "**"`. | Not excepted; `failed`. | R-018 |
| T-017 | Unused exception | Exception matching nothing. | Listed unused; exit code unchanged. | R-019 |
| T-018 | Location | Problem on line 1 of `crates/app/src/main.rs`; JSON. | Path `crates/app/src/main.rs`, line 1. | R-020 |
| T-019 | Deny and warn | Same problem at `deny`, then `warn`. | `deny`: exit 1. `warn`: shown, exit 0. | R-021, R-022 |
| T-020 | JSON document | Passing, failing, config-error runs. | One parseable document each, all fields. | R-023 |
| T-021 | JSON fields fixed | Compare all field names and statuses with a checked-in list. | Match. | R-024 |
| T-022 | Same output | Repeat runs, another path, JSON and piped human, with and without `NO_COLOR`. | Byte-identical apart from `output`; no color. | R-025, R-026 |
| T-023 | Explain hint | Failing rule, human output. | Ends with `more: cargo foundry explain` and its ID. | R-027 |

## 6. Decision (Required)

- **Outcome:** Accepted
- **Date:** 2026-11-30
- **Decided by:** luigi liu
- **Rationale:** Defines the base every rule needs: one optional config file, one trusted
  `check` result, visible exceptions, and human and JSON output.
- **Conditions / follow-ups:** Update the implementation to match this design: remove
  `init`, make `foundry.toml` optional with a default config, add `explain --format json`,
  and use the new rule and test IDs.
