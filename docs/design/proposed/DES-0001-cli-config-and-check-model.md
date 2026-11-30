# DES-0001: CLI, configuration and check model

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

The [charter](../../charter.md) defines Foundry as a rules-as-code tool for Rust
repositories: one small config file, one `cargo` command, and the same result on a laptop
and in CI. No code exists yet. This is the first design. It defines the parts every other
design builds on:

- the `cargo-foundry` command line (`check`, `explain`, `init`);
- the `foundry.toml` config file, schema version 1;
- the check model: rule results, statuses, diagnostics, notes and exceptions;
- exit codes and the human and JSON output formats.

The MVP has five rules. Their behavior is defined in their own designs, which are in
review at the same time and will be placed in [`docs/design/proposed/`](./). This design
only refers to them:

| Rule ID | Design | Summary |
|---|---|---|
| `arch.crate-dependency` | DES-0002 (in review) | Workspace crates must not depend on crates that a boundary denies. |
| `tool.fmt`, `tool.clippy`, `tool.test` | DES-0003 (in review) | Run `cargo fmt`, `cargo clippy` and `cargo test` as required checks. |
| `integrity.policy-weakening` | DES-0004 (in review) | Report changes to `foundry.toml` that weaken the policy compared with a git base ref. |

The code is split into two crates:

- `crates/foundry-core` (library): config, check engine, rules, diagnostics and reporters.
- `crates/cargo-foundry` (binary `cargo-foundry`): the CLI, built with `clap`. Cargo runs
  it when the user types `cargo foundry ...`.

Relevant facts:

- Cargo runs any `cargo-<name>` binary on `PATH` as `cargo <name>`, and passes `<name>` as
  the first argument
  ([Cargo Book: custom subcommands](https://doc.rust-lang.org/cargo/reference/external-tools.html#custom-subcommands)).
- When Cargo runs a subcommand, it sets the `CARGO` environment variable to the path of
  its own executable, so the subcommand can use the same toolchain
  ([Cargo Book: environment variables](https://doc.rust-lang.org/cargo/reference/environment-variables.html#environment-variables-cargo-sets-for-3rd-party-subcommands)).
- `cargo locate-project --workspace --message-format plain` prints the path of the
  workspace root `Cargo.toml`. It does not resolve dependencies or use the network
  ([Cargo Book: cargo locate-project](https://doc.rust-lang.org/cargo/commands/cargo-locate-project.html)).
- Today, projects that want the same kind of gate write CI scripts by hand that call
  `cargo fmt`, `cargo clippy`, `cargo test`, and sometimes `cargo deny`. These scripts
  differ between projects, are not run locally in the same way, and report results as
  free-form text.

## 2. Problem Definition (Required)

Foundry needs one stable contract that people, AI agents and CI can all depend on. That
contract answers four questions:

1. Where are a project's rules written, and what does a valid file look like?
2. What does "a rule passed" mean, and how is a check that did not complete shown?
3. How are allowed exceptions recorded and shown?
4. How does a caller (a person, an agent or CI) read the result?

Without a precise answer, each rule would report results in its own way. A typo in the
config could silently turn a check off. A tool that failed to start could look like a
pass. An agent could not reliably parse the output. These are exactly the failures that
goals G1 to G3 exist to prevent. Every later design depends on this one, so it has to be
settled first.

### 2.1 Goals (Required)

- Define a small, strict config file in which a mistake is an error, never a silent change
  in behavior (G1).
- Define one command that runs every enabled rule and never shows an incomplete check as
  passed (G2).
- Define diagnostics and output formats that tell people and tools what is wrong and how to
  fix it (G3).
- Make exceptions explicit, scoped, justified and always visible (principle 9).
- Let a project start with one command (`init`) without overwriting its own files (G5).
- Give the same output for the same inputs, with no network and no AI model (principle 3).

### 2.2 Non-goals

- Rule behavior. The matching, tool invocation and diffing logic belongs to DES-0002,
  DES-0003 and DES-0004.
- Generating agent instructions (`AGENTS.md`), Agent Skills, semver checks and decision
  record (ADR) tooling.
- Incremental mode (`--changed`), rule selection (`--only`), plugins and user-defined
  commands.
- SARIF or other output formats besides human and JSON.
- Baseline files that record existing violations (principle 10). Exceptions are the only
  MVP mechanism.
- Finding weakened tests in source code.
- Running rules in parallel.
- Making the text captured from external tools deterministic. The owning rule prepares
  it, and the reporter prints it unchanged (Section 3.2.4).
- Special handling of interrupts (Ctrl-C). Foundry keeps the default behavior: Foundry and
  the tools it started stop, and no report is printed. A later design may define more.

## 3. Solution (Required)

### 3.1 Overview

```
cargo foundry check
   │
   ├─ 1. find the workspace root ($CARGO locate-project) ── fails ──► exit 2
   ├─ 2. load and validate <root>/foundry.toml ── any error ──► exit 2
   ├─ 3. resolve each rule's level (configured, or its default)
   ├─ 4. run each enabled rule in rule-ID order ──► Ok(outcome) | Err(error) | panic
   ├─ 5. apply exceptions to findings ──► diagnostics (active or excepted)
   ├─ 6. apply any level override; compute each rule's status and the overall status
   └─ 7. print the report (human or JSON) ──► exit 0 or 1
```

`foundry-core` holds steps 2 to 7 behind a library API. `cargo-foundry` only parses
arguments, finds the workspace root, calls the library, prints the result and sets the
exit code.

### 3.2 Detailed design (Required)

#### 3.2.1 Command line

```
cargo foundry check   [--format human|json] [--manifest-path PATH]
cargo foundry explain <RULE-ID>
cargo foundry init    [--manifest-path PATH]
cargo foundry --help | --version
```

- **Argument parsing.** `clap` is set up the usual way for Cargo subcommands: a top-level
  command named `cargo` (`bin_name = "cargo"`) with a single `foundry` subcommand that holds
  `check`, `explain` and `init`. So the binary always expects `foundry` as its first
  argument, as Cargo passes it. Running `cargo-foundry check` directly, without `foundry`,
  is a usage error.
- **Which `cargo`.** For every Cargo command it runs (`locate-project`, `metadata`, `fmt`,
  `clippy`, `test`), Foundry runs the program named by `$CARGO` when that variable is set
  and non-empty, and `cargo` from `PATH` otherwise. An empty `CARGO` is treated as unset,
  because an empty program name can never start. This keeps the toolchain the user chose,
  for example with `cargo +nightly foundry check`.
- **Workspace root.** `check` and `init` find the root by running
  `<cargo> locate-project --workspace --message-format plain`, adding
  `--manifest-path PATH` when the user gave it. The root is the directory that holds the
  printed `Cargo.toml`. Foundry does not look for `foundry.toml` anywhere else. If the root
  cannot be found (for example outside a Cargo project, or because `cargo` cannot be
  started), Foundry exits 2 with "no Cargo workspace found" and the reason.
- **`check`** loads `<root>/foundry.toml`, runs the enabled rules and prints a report. If
  the file is missing, `check` exits 2 and suggests `cargo foundry init`. A project with
  no policy file has not adopted Foundry, and a pass would be misleading.
- **`explain <RULE-ID>`** prints the documentation of one rule: what it checks, why it
  matters, its default level, its parameters, how to fix a violation, and an example
  config. It needs no workspace and no config. An unknown ID exits 2 and lists the known
  IDs.
- **`init`** creates `<root>/foundry.toml` using an exclusive create
  (`OpenOptions::create_new`). If the file already exists, `init` exits 2, prints the
  path, and leaves the file unchanged. The generated file is valid as written:

  ```toml
  # Foundry policy. Run `cargo foundry explain <RULE-ID>` for details on any rule.
  schema-version = 1

  [rules]
  "arch.crate-dependency" = "deny"
  "tool.fmt" = "deny"
  "tool.clippy" = "deny"
  "tool.test" = "deny"
  # Set `base` to the branch that changes are merged into.
  "integrity.policy-weakening" = { level = "deny", base = "origin/main" }

  # Example boundary: crate `my-domain` must not depend on `my-infra`.
  # [[architecture.boundaries]]
  # from = "my-domain"
  # deny = ["my-infra"]
  ```

  Every rule is listed explicitly, even when the value equals the default. This makes the
  policy visible, and later weakenings show up as diffs (DES-0004).
- **Streams.** Reports go to stdout. Progress messages and usage errors go to stderr. In
  JSON mode, stdout holds exactly one JSON document and nothing else.

#### 3.2.2 Config file: `foundry.toml`, schema version 1

| Key | Type | Required | Meaning |
|---|---|---|---|
| `schema-version` | integer | yes | The only accepted value is `1`. |
| `[rules]` | table | no | Maps a rule ID to a level string, or to a table with `level` plus rule parameters. |
| `[architecture]` | table | no | Project structure facts. In v1 it holds only `boundaries`. |
| `[[architecture.boundaries]]` | array of tables | no | `from` (string, `*` glob), `deny` (non-empty array of strings, `*` glob), `include-dev` (bool, default `false`), `reason` (non-empty string, optional). DES-0002 defines what they mean. |
| `[[exceptions]]` | array of tables | no | `rule` (rule ID), `path` (glob), `reason` (non-empty string). |

**Levels:**

- `"allow"`: the rule is disabled. It does not run.
- `"warn"`: the rule runs. Its failures and errors are reported but do not fail the check.
- `"deny"`: the rule runs. Its failures and errors fail the check.

**Rule entry forms:**

```toml
[rules]
"tool.fmt" = "warn"                                                   # short form
"integrity.policy-weakening" = { level = "deny", base = "origin/main" } # table form
```

In the table form, `level` is required. Every other key is a parameter that the rule
declares, with the declared type; anything else is a config error. When the resolved level
is not `allow`, every required parameter has to be present. A rule that is not listed uses
its documented default level. If that default enables the rule and the rule has a required
parameter, the missing parameter is a config error. This applies to
`integrity.policy-weakening`, whose default is `deny` and whose `base` parameter is
required.

**Why boundaries live outside `[rules]`:** boundaries describe the project's intended
structure. The rule level only says how strictly that structure is enforced. Keeping them
apart lets a project switch the rule to `warn` without touching the structure. It also
lets future rules read the same facts.

**Exceptions:**

- `path` is a glob over the diagnostic's `location.file`. That path is relative to the
  workspace root and uses `/` as the separator.
- Globs are compiled with `globset` as
  `GlobBuilder::new(path).literal_separator(true).backslash_escape(true).build()` and
  matched against the whole path. Supported syntax: `*` (any characters within one path
  segment, never `/`), `**` (zero or more whole segments), `?` (one character other than
  `/`), `[...]` and `[!...]` (character classes), `{a,b}` (alternatives), and `\` to
  escape the next character. For example, `crates/*` does not match
  `crates/legacy/Cargo.toml`, and `crates/**/Cargo.toml` matches `crates/Cargo.toml`.
- A `path` that is empty, starts with `/` or `./`, contains a `..` segment, or that
  `globset` rejects is an invalid glob. Foundry does not rewrite paths.
- An exception applies to a diagnostic only when the rule ID is equal and the glob matches
  the diagnostic's `location.file`. A diagnostic with no location can never be excepted.
  Such diagnostics usually cover the whole workspace (for example a test-suite failure),
  so a path cannot scope them honestly.
- Each rule declares whether its diagnostics can have a location. An exception for a rule
  that never produces locations (in the MVP, the `tool.*` rules, see DES-0003) is a config
  error, because it could never match. Its message says that the rule never produces
  locations and does not accept exceptions.
- Each rule also declares whether it accepts exceptions at all (`accepts_exceptions`). An
  exception for a rule that does not accept exceptions is a config error, even when the
  rule is at level `allow`. In the MVP, the `tool.*` rules (DES-0003) and
  `integrity.policy-weakening` (DES-0004) do not accept exceptions. For
  `integrity.policy-weakening`, one exception on `foundry.toml` would hide every future
  weakening.
- Otherwise, an exception for a rule at level `allow` is valid. It is listed under
  `unused-exceptions`, because a disabled rule produces nothing to match.

**Config errors.** All of the following are config errors:

- the file cannot be read, or the TOML is invalid;
- `schema-version` is missing, not an integer, or not `1`;
- an unknown key at any level, including inside boundaries and exceptions;
- an unknown rule ID in `[rules]` or in `exceptions.rule`;
- a level other than `allow`, `warn` or `deny`;
- a table-form rule without `level`;
- a parameter that is unknown or has the wrong type, or a required parameter that is
  missing;
- a boundary with a missing or mistyped `from` or `deny`;
- a boundary with an empty `deny`, an empty or mistyped `reason`, a pattern that is empty
  or has a character outside `[A-Za-z0-9_*-]`, or the same `from` as another boundary
  (defined by DES-0002);
- an exception with a missing field, an empty or whitespace-only `reason`, an invalid
  glob, or a `rule` that never produces locations;
- an exception whose `rule` does not accept exceptions, at any level (in the MVP,
  `integrity.policy-weakening`, defined by DES-0004, and the `tool.*` rules).

**How validation works.** Foundry parses the file into a document that keeps source spans
(for example `toml_edit`'s span-keeping document type, or `toml::Spanned` values). It then
walks the document by hand and collects every error it finds. It does not use serde
`deny_unknown_fields`, which stops at the first error and loses positions.

Each config error reports:

- `file`: `foundry.toml`;
- `line` and `column`: 1-based, where `column` counts Unicode characters; `null` when
  the error has no position (for example a missing `schema-version`);
- `key`: the key path, or `null` when the error is not about a key;
- `message`, and `help` where useful (for example the list of known rule IDs).

**Key path format.** Segments are joined with `.`. A key made only of `A-Z a-z 0-9 _ -`
is written as is. Any other key is written in double quotes, using TOML basic-string
escapes. An array element is written as `[i]`, 0-based. Examples: `schema-version`,
`rules."tool.fmt".level`, `architecture.boundaries[0].form`, `exceptions[2].reason`.

A TOML syntax error stops parsing, so it is reported on its own.

#### 3.2.3 Check model

Each rule is a value in a static registry in `foundry-core`:

```rust
pub trait Rule {
    fn id(&self) -> RuleId;                    // e.g. "tool.fmt"
    fn default_level(&self) -> Level;          // Allow | Warn | Deny
    fn params(&self) -> &'static [ParamSpec];  // name, type, required
    fn has_locations(&self) -> bool;           // can its diagnostics have a location?
    fn accepts_exceptions(&self) -> bool;      // may `[[exceptions]]` name this rule?
    fn disabled_notice(&self) -> Option<&'static str>; // shown when the rule is `allow`
    fn doc(&self) -> &'static RuleDoc;         // the text printed by `explain`
    fn run(&self, ctx: &CheckContext) -> Result<RuleOutcome, RuleError>;
}

pub struct RuleOutcome {
    pub findings: Vec<Finding>,
    pub notes: Vec<String>,   // information only; never changes the status
    pub level_override: Option<EnabledLevel>, // may only raise the level
}

pub struct RuleError {
    pub reason: String,       // what went wrong; never empty
    pub help: Option<String>, // how to fix it, for example an install command
}
```

`Finding` holds `message`, an optional `location { file, line }`, an optional `help`, and
an optional `output` (text from an external tool, as prepared by the owning rule, for
example with the DES-0003 tail algorithm). The engine, not the rule, adds the rule ID and
level. Results use an `EnabledLevel` type (`Warn | Deny`), so a disabled rule cannot
produce a result at all.

**Errors.** A rule that cannot complete returns `Err(RuleError)`. `reason` says what went
wrong and holds any detail the reader needs, for example the program name and the
operating system error, or the last lines of a tool's stderr. `help` says how to fix it,
for example "Install it with `rustup component add clippy`." An `error` result has no
diagnostics.

**Level override.** A rule may set `level_override` to raise its own level for this run
(DES-0004 uses it so that lowering `integrity.policy-weakening` cannot weaken its own
result). The engine uses the override only when it is stronger than the resolved level. A
weaker or equal value is ignored, so a rule can never lower its level. The raised level is
used for the result's `level`, its diagnostics' `level`, the summary line and the exit
code.

**Disabled notice.** A rule may declare a `disabled_notice`. When the rule is at level
`allow`, the notice is shown with the disabled rules (Section 3.2.4), so that turning the
rule off stays visible. In the MVP only `integrity.policy-weakening` declares one
(DES-0004).

**Notes** carry information that is not a violation, for example "`foundry.toml` does not
exist at `origin/main`; the policy is being introduced" (DES-0004). Notes are shown in
both formats. They never change a rule's status or the exit code.

**Engine entry point.** `foundry_core::check(config, ctx, options)` takes
`CheckOptions { skip: BTreeSet<RuleId> }`. Rules in `skip` are not started and get status
`not-run`. In the MVP the CLI always passes an empty set. Tests use it to produce
`not-run` results.

The engine turns the return value of `run` into a status:

| `run` returns | Status |
|---|---|
| `Ok(outcome)`, every finding excepted or no findings | `passed` |
| `Ok(outcome)`, at least one finding not excepted | `failed` |
| `Err(RuleError)`, or `run` panics | `error` |
| (rule was in `options.skip`) | `not-run` |

A rule has no way to return "passed" directly: it can only return findings (and notes) or
an error. This makes it hard to write a rule that reports success after failing to run
(principle 2).

**Panics.** The engine calls `std::panic::catch_unwind(AssertUnwindSafe(|| rule.run(ctx)))`.
The reason is `rule panicked: <message>`, where the message is the panic payload as
`&str` or `String`. If the payload is neither, the reason is `rule panicked`. The help is
`None`. The default
panic hook is kept, so the panic text also goes to stderr for debugging. It does not reach
stdout. This only works when panics unwind, so the workspace MUST NOT set
`panic = "abort"` in any profile used to build `cargo-foundry` (R-060).

**Rule order.** Rules run one at a time in ascending rule-ID order. For example,
`tool.clippy` runs before `tool.fmt`, and `tool.fmt` before `tool.test`. Results are
reported in the same order. Within a result, the engine keeps the diagnostics in the order
the rule returns them. Each rule design defines that order, and it has to be the same for
the same inputs.

**Exceptions.** Each finding is checked against the exceptions for its rule, in file
order:

- A matched finding becomes a diagnostic with `excepted = { reason, index }`, taken from
  the first exception in file order that matches. `index` is the exception's 0-based
  position in `[[exceptions]]`. The diagnostic stays in the output.
- An exception that matched nothing, including one for an `allow` rule, is listed in the
  output under `unused-exceptions`, so stale exceptions can be removed. This list does not
  affect the exit code.

**Overall status and exit code** (first match wins):

| Condition | Overall status | Exit code |
|---|---|---|
| Usage error detected by `clap` (bad flag, unknown subcommand) | none: text on stderr only | 2 |
| No workspace root, `foundry.toml` missing or unreadable, or invalid config | `config-error` | 2 |
| Any `deny` rule has status `failed` or `error` | `failed` | 1 |
| Any rule has status `not-run` | `incomplete` | 0 |
| Otherwise | `passed` | 0 |

A `warn` rule that fails or errors is shown in full but does not change the exit code.

#### 3.2.4 Output formats

**Human (default).** The human format is meant for reading. It is not a stable interface;
tools use JSON. Paths are relative to the workspace root.

```
PASS   integrity.policy-weakening  (deny)
FAIL   arch.crate-dependency       (deny)  1 violation, 1 excepted
  deny: crate `my-domain` depends on `my-infra`, denied by boundary `my-domain`
    --> crates/domain/Cargo.toml:14
    help: move the code that needs `my-infra` into an adapter crate, or remove the dependency
  excepted: crate `legacy` depends on `my-infra`
    --> crates/legacy/Cargo.toml:9
    reason: Migration tracked in #12 (exception #0)
  more: cargo foundry explain arch.crate-dependency
ERROR  tool.clippy                 (deny)  could not run `cargo clippy`: no such command
  help: Install it with `rustup component add clippy`.
  more: cargo foundry explain tool.clippy
PASS   tool.fmt                    (deny)
FAIL   tool.test                   (warn)  1 violation
  ...
disabled: (none)

Result: FAILED. deny: 1 failed, 1 error. warn: 1 failed.
```

Notes are printed as `note: <text>` lines under their result. Captured tool `output` is
printed indented under its diagnostic. An error's help is printed as `help: <text>` under
the `ERROR` line. The `disabled:` line lists the rule IDs at level `allow`, separated by
`, `, and each disabled notice follows it as an indented `note: <text>` line, in rule-ID
order.

**JSON (`--format json`).** This format is the stable interface. Keys use kebab-case, to
match `schema-version`. An optional field with no value is present and set to `null`.

```json
{
  "schema-version": 1,
  "status": "failed",
  "summary": { "passed": 2, "failed": 2, "error": 1, "not-run": 0 },
  "results": [
    {
      "rule": "arch.crate-dependency",
      "level": "deny",
      "status": "failed",
      "error": null,
      "error-help": null,
      "notes": [],
      "diagnostics": [
        {
          "rule": "arch.crate-dependency",
          "level": "deny",
          "message": "crate `my-domain` depends on `my-infra`, denied by boundary `my-domain`",
          "location": { "file": "crates/domain/Cargo.toml", "line": 14 },
          "help": "move the code that needs `my-infra` into an adapter crate, or remove the dependency",
          "output": null,
          "excepted": null
        },
        {
          "rule": "arch.crate-dependency",
          "level": "deny",
          "message": "crate `legacy` depends on `my-infra`",
          "location": { "file": "crates/legacy/Cargo.toml", "line": 9 },
          "help": null,
          "output": null,
          "excepted": { "reason": "Migration tracked in #12", "index": 0 }
        }
      ]
    },
    {
      "rule": "tool.clippy",
      "level": "deny",
      "status": "error",
      "error": "could not run `cargo clippy`: no such command",
      "error-help": "Install it with `rustup component add clippy`.",
      "notes": [],
      "diagnostics": []
    }
  ],
  "disabled": [],
  "disabled-notes": [],
  "unused-exceptions": []
}
```

The results for `integrity.policy-weakening`, `tool.fmt` and `tool.test` are left out of
this example. A real report has one result for every enabled rule.

Field details:

- `summary` counts rule results by status. It does not count diagnostics.
- `error` holds the `RuleError` reason and `error-help` its help. Both are present on every
  result. They are `null` unless the status is `error`, and `error-help` is also `null`
  when the rule gave no help.
- `notes` is always present, possibly `[]`.
- `disabled` is an array of the rule IDs at level `allow`, sorted.
- `disabled-notes` is an array of the disabled notices of the rules in `disabled`, in
  rule-ID order, possibly `[]`.
- `unused-exceptions` items have the form
  `{ "index": 1, "rule": "arch.crate-dependency", "path": "crates/old/**", "reason": "..." }`,
  sorted by `index`.
- `output` holds text from an external tool, as prepared by the owning rule (for example
  with the DES-0003 tail algorithm), or `null`. The reporter does not change it further.

For every failure after argument parsing (no workspace root, missing or unreadable
`foundry.toml`, invalid TOML, invalid config), `--format json` prints one document:

```json
{
  "schema-version": 1,
  "status": "config-error",
  "errors": [
    { "file": "foundry.toml", "line": 6, "column": 1, "key": "rules.\"tool.fmtt\"",
      "message": "unknown rule ID `tool.fmtt`",
      "help": "known rule IDs: arch.crate-dependency, integrity.policy-weakening, tool.clippy, tool.fmt, tool.test" }
  ]
}
```

When no workspace root is found, the error has `file`, `line`, `column` and `key` set to
`null`. Only usage errors that `clap` detects are printed as text on stderr, because they
happen before the format is known.

**Determinism.** Text that Foundry writes itself contains no timestamps, durations or
absolute paths. Captured tool `output` comes from the tool's own text and can vary between
runs (for example `cargo test` timings). Terminal color is the only environment-dependent content in
human output, and it is never emitted when stdout is not a terminal or `NO_COLOR` is set.

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | `cargo-foundry` MUST provide the subcommands `check`, `explain` and `init` under `cargo foundry`. | One stable entry point. | T-005, T-007, T-028 |
| R-002 | `cargo-foundry` MUST exit 2 for an unknown subcommand, invalid arguments, or a first argument other than `foundry`. | Argument mistakes must never look like a result. | T-001 |
| R-003 | `check` and `init` MUST use the workspace root reported by `cargo locate-project --workspace`, with `--manifest-path` when given. | The same policy file is used from any directory. | T-002 |
| R-004 | `check` and `init` MUST NOT read or write any `foundry.toml` other than `<root>/foundry.toml`. | A stray file in a member crate must not change the policy. | T-002 |
| R-005 | `check` and `init` MUST exit 2 when the workspace root cannot be found, including when `cargo` cannot be started. | No policy can apply without a workspace. | T-003, T-033 |
| R-006 | Foundry MUST run the program named by `$CARGO` for every Cargo command when `$CARGO` is set and non-empty, and `cargo` from `PATH` otherwise. | Results use the toolchain the user chose. | T-033 |
| R-007 | `check` MUST exit 2 with a message that suggests `cargo foundry init` when `<root>/foundry.toml` is missing. | A project with no policy must not pass by default (G2). | T-004 |
| R-008 | `init` MUST create a `foundry.toml` that passes config validation without edits. | One-step adoption (G5). | T-005 |
| R-009 | The file created by `init` MUST list every MVP rule with an explicit level. | Later weakenings show up as diffs. | T-005 |
| R-010 | `init` MUST NOT modify an existing `foundry.toml`. | Never overwrite a project's settings (G5). | T-006 |
| R-011 | `init` MUST exit 2 when `<root>/foundry.toml` already exists. | The refusal is visible to scripts. | T-006 |
| R-012 | `explain <RULE-ID>` MUST print the rule's purpose, default level, parameters, how to fix a violation and an example config. | Every problem can be explained (G3). | T-007 |
| R-013 | `explain` with an unknown rule ID MUST exit 2. | A typo is not a result. | T-008 |
| R-014 | The error for an unknown rule ID in `explain` MUST list every known rule ID. | A typo gets a correction. | T-008 |
| R-015 | Config validation MUST reject a file whose `schema-version` is missing, is not an integer, or is not `1`. | Never guess the meaning of an unknown schema. | T-009 |
| R-016 | Config validation MUST reject unknown keys at every level of the file. | A misspelled key must not silently turn a check off (G1). | T-010 |
| R-017 | Config validation MUST reject an unknown rule ID in `[rules]` or in `exceptions.rule`. | A misspelled rule must not leave the real rule at its default. | T-011 |
| R-018 | Config validation MUST reject any level other than `allow`, `warn` or `deny`. | Only defined levels. | T-012 |
| R-019 | Config validation MUST reject a table-form rule entry without `level`. | The level is never guessed. | T-013 |
| R-020 | Config validation MUST reject a rule parameter that the rule does not declare or that has the wrong type. | A rule never runs with a guessed configuration. | T-010, T-013 |
| R-021 | Config validation MUST reject an enabled rule (configured or by default) that lacks a required parameter. | A rule never runs with a guessed configuration. | T-014 |
| R-022 | Config validation MUST reject an exception whose `rule`, `path` or `reason` is missing, whose `reason` is empty or only whitespace, or whose `path` is an invalid glob as defined in Section 3.2.2. | Every exception has a scope and a reason (principle 9). | T-016 |
| R-023 | Config validation MUST reject an exception whose `rule` never produces diagnostics with a location. | Such an exception could never match and would mislead readers. | T-034 |
| R-024 | Exception paths MUST be matched with the glob settings and syntax defined in Section 3.2.2. | Every implementation excepts the same files. | T-039 |
| R-025 | A rule not listed in `[rules]` MUST run at the default level shown by `explain` for that rule. | The behavior is predictable and documented. | T-015 |
| R-026 | On any config error, `check` MUST NOT run any rule. | A broken policy is never half-applied. | T-017 |
| R-027 | `check` MUST exit 2 on any config error. | The caller can tell "the policy is broken" apart from "the code is broken". | T-017 |
| R-028 | Each config error MUST be reported with its file, key path and message, and with its line and column when known. | The error is easy to find and fix. | T-017 |
| R-029 | Config validation SHOULD report every config error in one run. | Agents fix all problems in one pass. Deviation is acceptable after a TOML syntax error, where parsing cannot continue. | T-018 |
| R-030 | `check` MUST produce exactly one result for each enabled rule (level `warn` or `deny`). | Every enabled rule is visible (G2). | T-019 |
| R-031 | `check` MUST NOT produce a result for a rule at level `allow`. | A disabled rule is never shown as checked. | T-019 |
| R-032 | `check` MUST list every rule at level `allow` under `disabled`. | Disabled rules stay visible (G2). | T-019 |
| R-033 | A rule that cannot complete, including a rule that panics, MUST have status `error`. | A check that did not complete must never pass (G2). | T-020, T-021 |
| R-034 | A result with status `error` MUST include a non-empty reason in `error`, and MUST have `error-help` set to the rule's help, or `null` when the rule gave none. Human output MUST print that help as `help:` under the `ERROR` line. | The reader knows what went wrong and how to fix it. | T-020, T-021, T-040 |
| R-035 | A `not-run` result MUST NOT be counted or shown as passed. | Skipped checks stay visible (G2). | T-022 |
| R-036 | The overall status MUST be `incomplete` when no `deny` rule failed or errored and at least one rule is `not-run`. | Skipped checks stay visible (G2). | T-022 |
| R-037 | A rule's notes MUST NOT change its status or the exit code. | Information is never confused with a violation. | T-035 |
| R-038 | Each diagnostic MUST contain the rule ID, the level and a message. | Every problem names its source. | T-023 |
| R-039 | A diagnostic's `location.file` MUST be relative to the workspace root and use `/` as the separator. | Diagnostics are the same on every machine. | T-023 |
| R-040 | A diagnostic's `location.line`, when present, MUST be 1-based. | Editors and agents can jump to the line. | T-023 |
| R-041 | A diagnostic matched by an exception MUST be reported as excepted with the reason and index of the first matching exception in file order. | Exceptions are visible, never hidden (principle 9), and the result is unambiguous. | T-024, T-036 |
| R-042 | An excepted diagnostic MUST NOT count toward the rule failing. | An approved exception does not block work. | T-024 |
| R-043 | A diagnostic without a location MUST NOT be excepted. | A path cannot honestly scope a workspace-wide failure. | T-025 |
| R-044 | A rule result MUST be `failed` if and only if the rule completed with at least one diagnostic that is not excepted. | One clear meaning for `failed`. | T-024, T-026 |
| R-045 | `check` MUST list every exception that matched no diagnostic under `unused-exceptions`. | Stale exceptions can be found and removed (principle 10). | T-027 |
| R-046 | Unused exceptions MUST NOT change the exit code. | Cleaning up is encouraged, not forced. | T-027 |
| R-047 | `check` MUST exit 1 when any `deny` rule has status `failed` or `error`. | A required check that did not pass blocks the change. | T-020, T-026 |
| R-048 | `check` MUST exit 0 when the config is valid and no `deny` rule has status `failed` or `error`. | Passing code is not blocked. | T-024, T-028, T-029 |
| R-049 | A `warn` rule with status `failed` or `error` MUST NOT change the exit code. | Rough checks can be tried without blocking work (principle 12). | T-029 |
| R-050 | A `warn` rule with status `failed` or `error` MUST be reported with all its diagnostics or its reason. | Warnings are still actionable. | T-029 |
| R-051 | With `--format json`, every run that gets past argument parsing MUST write exactly one JSON document to stdout and nothing else. | Tools and agents can always parse the output (G3). | T-003, T-004, T-017, T-030 |
| R-052 | The JSON document MUST have a top-level `"schema-version": 1`. | Consumers can detect format changes. | T-017, T-030 |
| R-053 | The JSON document MUST contain the fields defined in Section 3.2.4 for its status. | One field contract for all consumers. | T-017, T-030 |
| R-054 | Within output schema version 1, Foundry MUST NOT remove or rename a JSON field, change a field's meaning, or add a status value. | Consumers written today keep working. | T-037 |
| R-055 | Given the same repository contents, config and tool versions, JSON output MUST be byte-identical, apart from the values of `output` fields. | Local and CI results match (G2, principle 3). Captured tool text is outside Foundry's control. | T-031 |
| R-056 | Given the same inputs, human output with color disabled MUST be byte-identical, apart from the lines that print `output`. | Local and CI results match. | T-031 |
| R-057 | Human output MUST NOT contain color codes when stdout is not a terminal or `NO_COLOR` is set. | Piped and CI output stays plain and comparable. | T-031 |
| R-058 | Results MUST be ordered by rule ID. Within a result, diagnostics MUST keep the order the rule returns them, which each rule design defines. | Stable order makes output comparable, and each rule knows the most useful order for its diagnostics. | T-031, T-041 |
| R-059 | Foundry's own code MUST NOT access the network or an AI model during `check`, `explain` or `init`. | Same result every time (principle 3). | T-032 |
| R-060 | No Cargo profile used to build `cargo-foundry` MUST set `panic = "abort"`. | Panic handling (R-033) relies on unwinding. | T-038 |
| R-061 | Human output SHOULD end each result that did not pass with `more: cargo foundry explain <RULE-ID>`. | Leads the reader to the fix (G3). Deviation is acceptable when the explanation is already shown in full. | T-026 |
| R-062 | When a rule returns a `level_override` stronger than its resolved level, the engine MUST use the override for the result's level, its diagnostics' levels, the summary and the exit code. A weaker or equal override MUST be ignored. | A rule can protect its own level (DES-0004), but never lower it. | T-042 |
| R-063 | Config validation MUST reject an exception whose `rule` does not accept exceptions, whatever that rule's level is. | Some rules must never be excepted, for example `integrity.policy-weakening` (DES-0004). | T-034, T-043 |
| R-064 | For each rule at level `allow` that declares a disabled notice, `check` MUST show the notice under `disabled:` in human output and list it in `disabled-notes` in JSON. | Turning some rules off must stay visible (G2). | T-044 |

### 3.4 Compatibility and migration

- This is a new tool, so no existing users need to migrate.
- **Config schema.** `schema-version` lets later versions change the format. Foundry
  rejects versions it does not know instead of guessing. Each new schema version needs a
  design that includes a migration path.
- **JSON output.** Within `"schema-version": 1`, Foundry MAY add new fields. Fields are
  never removed, renamed or given a new meaning, and no status value is added (R-054).
  Consumers therefore need to ignore fields they do not know. Any breaking change needs a
  new output schema version.
- **Human output** is not guaranteed to stay the same between releases.
- **Rule IDs** are stable. A rule is never renamed. A rule that is removed is rejected
  with a message that names its replacement.
- **New rules.** A new rule whose default is `deny` would change results for existing
  configs when users upgrade. Section 7 has an open question on a policy for this.

### 3.5 Security and risk

| Risk | Mitigation |
|---|---|
| An agent turns a check off by editing `foundry.toml` (a typo, `"allow"`, a broad exception). | Strict validation (R-015 to R-023). Disabled rules and exceptions are always shown (R-032, R-041). `integrity.policy-weakening` (DES-0004) flags weakenings. CODEOWNERS review on `foundry.toml` (principle 8). |
| A tool that fails to start, or a crashed rule, looks like a pass. | The `Result`-based rule API, `catch_unwind` with unwinding required (R-060), and status `error` that fails `deny` rules (R-033, R-047). |
| `init` overwrites a file, for example through a race or a symlink. | Exclusive create (`create_new`). An existing path is never opened for writing (R-010). |
| `$CARGO` or `PATH` points at an unexpected program. | Foundry runs what the user's own environment selects, exactly as Cargo does. This is the same trust as running `cargo`. |
| `check` runs project code: `cargo test` and build scripts. | This is the same trust as running `cargo test`. Do not run `check` on untrusted repositories outside a sandbox. Config v1 cannot define arbitrary commands. |
| Users believe a green check means the code is correct. | The docs and `explain` text state what each rule cannot check (principle 11). |

## 4. Alternatives Considered (Required)

### 4.1 Do nothing

- **Description:** Projects keep hand-written CI scripts and written instructions.
- **Why rejected:** This leaves the problems in Section 2 unsolved. Scripts differ between
  projects, a missing tool often shows as a pass or as unclear text, and nothing ties
  exceptions to reasons. Every later Foundry feature also needs this contract.

### 4.2 Use an existing tool: plain CI scripts, `just`, `cargo-make` or `cargo xtask`

- **Description:** Define the gate as tasks in a task runner and rely on each tool's exit
  code.
- **Pros:** No new tool. Flexible. Widely known.
- **Cons:** No shared rule model or level system. No architecture rules. Exceptions cannot
  be tied to reasons. Output differs from tool to tool. Nothing stops a script edit from
  quietly removing a step.
- **Why rejected:** These tools run commands; they do not keep rules. DES-0003 still
  calls the same underlying tools, as principle 4 requires.

### 4.3 Use an existing tool: `cargo-deny`

- **Description:** Use `cargo-deny`'s `[bans]` section for dependency rules and keep the
  other checks in CI.
- **Pros:** Mature and widely used. It is the right tool for licenses, advisories and
  bans on outside crates. `[bans] deny` with `wrappers` also applies to workspace crates,
  so it can express some crate boundaries, such as "only `my-adapter` may depend on
  `my-infra`".
- **Cons:** It does not run fmt, clippy or tests. It does not detect when the policy
  itself is weakened. It gives no single combined result with per-rule statuses. It has
  no exceptions that carry a reason.
- **Why rejected:** It covers only part of this design's scope. DES-0002 compares it with
  `arch.crate-dependency` in detail. A later design may add a rule that runs `cargo-deny`
  rather than copying it.

### 4.4 Put the config in `Cargo.toml` under `[workspace.metadata.foundry]`

- **Description:** Keep the policy inside the root `Cargo.toml` instead of a separate
  file.
- **Pros:** One file fewer.
- **Cons:** CODEOWNERS cannot protect the policy separately from ordinary dependency
  edits. `integrity.policy-weakening` would have to diff a file that changes often for
  other reasons. Cargo ignores unknown metadata, which works against strict validation.
- **Why rejected:** Principle 8 needs rule changes to be reviewed on their own. A separate
  file makes that easy.

### 4.5 Lenient config (warn on unknown keys)

- **Description:** Ignore unknown keys and rule IDs with a warning, so that older Foundry
  versions accept newer files.
- **Pros:** Older Foundry versions can read files written for newer ones.
- **Cons:** A misspelled rule or key silently weakens the policy, and the warning is easy
  to miss in CI logs.
- **Why rejected:** Silent weakening goes against G1. `schema-version` handles format
  changes on purpose instead.

### 4.6 Treat a missing tool as "skipped" instead of `error`

- **Description:** Report a rule whose tool is not installed as skipped, with exit 0.
- **Pros:** `check` works on machines without, for example, clippy installed.
- **Cons:** An incomplete check is shown as acceptable, and CI can pass without running a
  required check.
- **Why rejected:** This goes against G2. A project that does not want the rule sets it to
  `"allow"`, and that choice is visible.

### 4.7 SARIF as the only machine format

- **Description:** Output SARIF instead of a custom JSON format.
- **Pros:** A known standard. Works with GitHub code scanning and other viewers.
- **Cons:** No natural place for per-rule statuses such as `error` and `not-run`, for
  disabled rules or for exception reasons. Verbose for agents.
- **Why rejected for MVP:** The check model needs those fields. SARIF may be added later as
  an extra reporter.

## 5. Testing (Required)

**Setup.** End-to-end tests run the built `cargo-foundry` binary with `assert_cmd`, passing
`foundry` as the first argument, as Cargo does. Each test uses a fixture workspace in a
temporary directory.

**Test seam.** Unless a test says otherwise:

- `$CARGO` points to a shim script. The shim appends each invocation's arguments to a log
  file. It passes `locate-project` and `metadata` to the real `cargo` (from
  `$REAL_CARGO`), and returns scripted exit codes and output for `fmt`, `clippy` and
  `test` (by default: exit 0, no output).
- The fixture is a git repository. Its committed `foundry.toml` is also stored at a ref
  named `refs/remotes/origin/main` (created with `git update-ref`), so
  `integrity.policy-weakening` with `base = "origin/main"` passes.
- Engine tests (T-021, T-022, T-025, T-035, T-040, T-041, T-042, T-044) call
  `foundry_core::check` directly with test-only rules.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | Bad invocation | Run `cargo foundry nosuchcommand`, then `cargo foundry check --format xml`, then the binary directly as `cargo-foundry check`. | Each exits 2 with a usage message on stderr. Nothing is printed on stdout. | R-002 |
| T-002 | Root found from a member crate | Given a valid `<root>/foundry.toml` and an invalid `crates/a/foundry.toml`, run `check` from `crates/a/`, then from another directory with `--manifest-path crates/a/Cargo.toml`. Then delete `<root>/foundry.toml` and run `init` from `crates/a/`. Delete it again and run `init` from another directory with `--manifest-path`. | Both `check` runs use the root file, ignore `crates/a/foundry.toml`, and give identical output. Each `init` creates `<root>/foundry.toml`. `crates/a/foundry.toml` stays byte-for-byte unchanged. | R-003, R-004 |
| T-003 | Not a Cargo project | In an empty directory, run `check`, `check --format json` and `init`. | Each exits 2 with "no Cargo workspace found". The JSON run prints one document with status `config-error` that parses. No file is created. | R-005, R-051 |
| T-004 | Missing config | Given a workspace with no `foundry.toml`, run `check`, then `check --format json`. | Both exit 2. The text names the expected path and suggests `cargo foundry init`. The JSON run prints one parseable document with status `config-error` and an error for `foundry.toml`. | R-007, R-051 |
| T-005 | `init` creates a valid file | Given a workspace with no `foundry.toml`, run `init`, then `check --format json`. | `init` exits 0. The file lists all five rules with explicit levels. `check` does not exit 2, and its status is not `config-error`. | R-001, R-008, R-009 |
| T-006 | `init` refuses to overwrite | Given an existing `foundry.toml` with custom content, run `init`. | Exit 2. The message names the file. The file is byte-for-byte unchanged. | R-010, R-011 |
| T-007 | `explain` known rules | Run `explain <id>` for each of the five rule IDs. | Each exits 0 and shows purpose, default level, parameters, fix guidance and an example. | R-001, R-012 |
| T-008 | `explain` unknown rule | Run `explain tool.fmtt`. | Exit 2. The output lists all five known IDs. | R-013, R-014 |
| T-009 | Bad schema version | Run `check` with `schema-version` missing, then set to `"1"`, then set to `2`. | Each run exits 2 with an error on `schema-version`. | R-015 |
| T-010 | Unknown keys | Run `check` with an unknown top-level key, then `"tool.fmt" = { level = "deny", color = true }`, then `[[architecture.boundaries]] form = "x"`, then an exception with a `note` key. | Each run exits 2 and names the key path, for example `rules."tool.fmt".color` and `architecture.boundaries[0].form`. | R-016, R-020 |
| T-011 | Unknown rule ID | Run `check` with `"tool.fmtt" = "deny"`, then with an exception for `rule = "arch.nope"`. | Each run exits 2. The help lists the known IDs. | R-017 |
| T-012 | Invalid level | Run `check` with `"tool.fmt" = "error"`. | Exit 2. The message names the allowed levels. | R-018 |
| T-013 | Bad table form | Run `check` with `"tool.fmt" = { }`, then with `"integrity.policy-weakening" = { level = "deny", base = 5 }`. | Both exit 2. The errors name `rules."tool.fmt".level` and `rules."integrity.policy-weakening".base`. | R-019, R-020 |
| T-014 | Missing required parameter | Run `check` with `"integrity.policy-weakening" = "deny"`, then with the rule not listed at all, then with `"allow"`. | The first two runs exit 2 with an error on the missing `base`. The `"allow"` run has no config error. | R-021 |
| T-015 | Default levels | Run `check --format json` with only `schema-version = 1` and the integrity rule set to `"allow"`. | Every other rule has the level that `explain` documents as its default. | R-025 |
| T-016 | Invalid exceptions | Run `check` with exceptions that lack `reason`, have `reason = "   "`, lack `path`, or have `path` set to `crates/[x`, `/crates/**`, `./crates/**` or `crates/../x`. | Each run exits 2 and names the problem. | R-022 |
| T-017 | Config error stops the run | Run `check --format json` with a config that has an unknown key and also a boundary that would be violated. | Exit 2. Stdout is one JSON document with `schema-version` 1, `status: "config-error"` and an error with file, key, line and column. There is no `results` field, and the shim log has no `metadata`, `fmt`, `clippy` or `test` entry. | R-026, R-027, R-028, R-051, R-052, R-053 |
| T-018 | All errors reported | Run `check` with three separate errors: an unknown rule, a bad level, and an exception without a reason. | All three errors appear in one run. | R-029 |
| T-019 | One result per enabled rule | Run `check --format json` with two rules at `"deny"`, one at `"warn"` and two at `"allow"`. | Exactly three results. The two `"allow"` rules appear only in `disabled`, sorted. | R-030, R-031, R-032 |
| T-020 | Rule cannot complete | Run `check` with `"integrity.policy-weakening" = { level = "deny", base = "refs/does-not-exist" }`. | The rule has status `error` with a non-empty `error` and a non-null `error-help` that explains how to fetch the ref (DES-0004). `diagnostics` is `[]`. Exit 1. | R-033, R-034, R-047 |
| T-021 | Rule panics | In an engine test, register a `deny` rule that panics with a `String` message, and one that panics with a non-string payload. Run the test both in the default and in the release profile. | The process does not abort. Both rules have status `error`. The reasons are `rule panicked: <message>` and `rule panicked`, and `error-help` is `null`. The overall status is `failed`. | R-033, R-034 |
| T-022 | `not-run` stays visible | In an engine test, pass one rule in `CheckOptions.skip` and let the others pass. Run the human reporter on the result. | Its status is `not-run`. `summary.passed` does not count it. The overall status is `incomplete`. The human output does not show it as PASS. | R-035, R-036 |
| T-023 | Diagnostic shape | Run `check --format json` with a boundary violation. | The diagnostic has `rule`, `level`, `message`, `location.file` equal to `crates/domain/Cargo.toml` (relative, with `/`), and a 1-based line or `null`. | R-038, R-039, R-040 |
| T-024 | Exception applied | Given a boundary violation in `crates/legacy/Cargo.toml` and an exception for `crates/legacy/**`, run `check`. | The diagnostic is shown as excepted with its reason and index. The rule is `passed`. Exit 0. | R-041, R-042, R-044, R-048 |
| T-025 | No exception without a location | In an engine test, a rule that declares locations returns a finding with no location, and an exception for that rule has `path = "**"`. | The diagnostic is not excepted. The rule is `failed`. | R-043 |
| T-026 | Deny failure | Run `check` with an active `deny` boundary violation. | The rule is `failed`. Exit 1. The human output ends the result with `more: cargo foundry explain arch.crate-dependency`. | R-044, R-047, R-061 |
| T-027 | Unused exception | Run `check --format json` with an exception that matches nothing, then with an exception for a rule set to `"allow"`. | Each exception is listed under `unused-exceptions` with its `index`, `rule`, `path` and `reason`. The exit code is the same as without the exception. | R-045, R-046 |
| T-028 | All pass | Run `check` on a fixture with no violations. | Overall status `passed`. Exit 0. | R-001, R-048 |
| T-029 | Warn failure and warn error | Set `"arch.crate-dependency" = "warn"` with an active violation, and run `check`. Then set `"integrity.policy-weakening" = { level = "warn", base = "refs/does-not-exist" }` with no other failures, and run `check`. | First run: the rule is `failed`, the diagnostic is shown, exit 0. Second run: the rule is `error`, the reason is shown, exit 0. | R-048, R-049, R-050 |
| T-030 | JSON document | Run `check --format json` on a failing fixture. | Stdout parses as exactly one JSON value with `schema-version` 1, `status`, `summary`, `results`, `disabled`, `disabled-notes` and `unused-exceptions`, and each result and diagnostic has the fields in Section 3.2.4. Progress text appears only on stderr. | R-051, R-052, R-053 |
| T-031 | Deterministic output | (a) Run `check --format json` twice, then copy the fixture to another absolute path and run again. (b) Repeat with human output piped, once with `NO_COLOR` unset and once set. (c) With the real `cargo` (no shim) and a fixture with a failing test, run `check --format json` from two different absolute paths. | (a) All outputs are byte-identical, results are in rule-ID order, and diagnostics are in the order their rule design defines. (b) All outputs are byte-identical and contain no color codes. (c) The outputs are byte-identical after setting every `output` field to `null`. | R-055, R-056, R-057, R-058 |
| T-032 | No network | On Linux, run `check`, `explain` and `init` on a fixture with only path dependencies, inside `unshare -rn` (a new user and network namespace with no network). If `unshare -rn true` fails, the test is skipped and prints why. | The results equal those from a normal run. | R-059 |
| T-033 | Which `cargo` runs | Run `check` with `$CARGO` set to the shim, then with `$CARGO` unset and the shim first on `PATH` as `cargo`, then with `CARGO=""` and the shim first on `PATH`, then with `$CARGO` set to a path that does not exist. | The first three runs log `locate-project` (and the rule commands) in the shim log. The fourth run exits 2 with "no Cargo workspace found". | R-005, R-006 |
| T-034 | Exception for a rule without locations | Run `check` with an exception for `rule = "tool.test"`. | Exit 2. The error names `exceptions[0].rule` and says the rule never produces locations and does not accept exceptions. | R-023, R-063 |
| T-035 | Passed with a note | In an engine test, a `deny` rule returns no findings and one note. (DES-0004 also tests the real case: `foundry.toml` absent at `base`.) | Status `passed`. The JSON result has the note in `notes`, the human output shows `note: ...`, and the overall status is `passed`. | R-037 |
| T-036 | Several exceptions match | Given one boundary violation and two exceptions that both match it, run `check --format json`. | The diagnostic's `excepted` has the reason and `index` of the first exception in file order. The second exception is listed in `unused-exceptions`. | R-041 |
| T-037 | JSON field contract | A golden test lists every JSON field name and status value that the reporters can produce (including `error-help`, `notes`, `disabled-notes` and `output`), and compares it with a checked-in list. | The lists match. Changing the checked-in list needs a design change. | R-054 |
| T-038 | Unwinding required | A test reads the workspace `Cargo.toml` and checks every profile. | No profile sets `panic = "abort"`. | R-060 |
| T-039 | Glob semantics | Run `check` with a violation in `crates/legacy/Cargo.toml` and, in turn, exceptions with paths `crates/*`, `crates/**/Cargo.toml` and `crates/legacy/Cargo.tom?`. Add a fixture crate at `crates/Cargo.toml` level is not needed: also test `crates/**/Cargo.toml` against `crates/Cargo.toml` in a unit test of the matcher. | `crates/*` does not match. `crates/**/Cargo.toml` and `crates/legacy/Cargo.tom?` match. In the unit test, `crates/**/Cargo.toml` matches `crates/Cargo.toml`. | R-024 |
| T-040 | Error with help | In an engine test, register a `deny` rule that returns `Err(RuleError { reason: "r", help: Some("h") })`, and one that returns `help: None`. Run the JSON and human reporters. | Both results are `error` with `error` = `"r"` and `diagnostics: []`. `error-help` is `"h"` for the first and `null` for the second. Human output prints `help: h` under the first `ERROR` line only. | R-034 |
| T-041 | Rule order kept | In an engine test, a rule returns findings in the order `b.toml:2`, `a.toml:9`, `a.toml:1`. | The diagnostics appear in exactly that order in JSON and human output. | R-058 |
| T-042 | Level override | In an engine test, a rule configured at `warn` returns one finding with `level_override: Some(Deny)`. A second rule configured at `deny` returns one finding with `level_override: Some(Warn)`. | The first result and its diagnostic have level `deny`, it counts as a `deny` failure in the summary, and the exit code is 1. The second result stays at `deny`. When the first rule returns no override, its result stays at `warn`. | R-062 |
| T-043 | Exception for a rule that rejects exceptions | Run `check` with an exception for `rule = "integrity.policy-weakening"`, once with the rule at `deny` (with a valid `base`) and once at `allow`. | Both runs exit 2. The error names `exceptions[0].rule` and says the rule does not accept exceptions. | R-063 |
| T-044 | Disabled notice | In an engine test, a rule at `allow` declares the notice `x is disabled`, and another rule at `allow` declares none. Run both reporters. | JSON `disabled` lists both IDs, and `disabled-notes` is `["x is disabled"]`. Human output has `note: x is disabled` under the `disabled:` line. | R-064 |

## 6. FAQ

**Q: Why does `check` fail with exit 2 when `foundry.toml` is missing, instead of running
the defaults?**

A: A project without a policy file has not adopted Foundry. If CI showed a pass, it would
suggest that rules were checked. Running `cargo foundry init` once fixes this.

**Q: Why can't I except a `tool.test` failure?**

A: Tool failures have no file location, and a path glob cannot scope them honestly. Such an
exception is a config error (R-023). If a tool check must not block, set its level to
`"warn"`. That change is visible and is reported by `integrity.policy-weakening`.

**Q: Why is captured tool output not deterministic?**

A: It is text from `cargo test`, `cargo clippy` and so on, which can include timings and
absolute paths. The owning rule shortens it and removes escape codes (DES-0003), and
Foundry puts the result in the `output` field without changing it further. Everything Foundry writes itself is deterministic (R-055, R-056).

**Q: Why does `init` set `base = "origin/main"` when my default branch differs?**

A: Foundry does not guess from git state in the MVP. The generated comment tells users to
adjust it, and a wrong ref shows up as a clear `error` result. Detecting the branch
automatically is an open question.

**Q: Why are rules run one at a time?**

A: Cargo commands share the build directory lock, so running them in parallel would mostly
wait anyway. Running them in order also makes output and failures easier to reason about.
Output order does not depend on how rules run.

**Q: Why does a `not-run` rule give exit 0?**

A: `not-run` only happens when the user explicitly skips a rule, for example with a future
`--only` option. The overall status `incomplete` keeps the skip visible. CI should run the
full command. The future `--only` design will review this choice again.

## 7. Open Questions

- Should `init` detect the default branch (for example from
  `git symbolic-ref refs/remotes/origin/HEAD`) instead of writing `origin/main`? —
  maintainers
- Should rules added after the MVP be required to default to `allow` or `warn` for one
  release, so that upgrading Foundry never makes CI fail without warning? — maintainers
- Should `explain` support `--format json` for agents? — maintainers

## 8. Decision (Required)

- **Outcome:**
- **Date:**
- **Decided by:**
- **Rationale:**
- **Conditions / follow-ups:**
