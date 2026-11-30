# DES-0003: Checks that run existing tools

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

Most Rust projects already use three quality gates: rustfmt for formatting, Clippy for lints, and `cargo test` for tests. They usually run them from a CI script, a Makefile, a `justfile` or a pre-commit hook, each set up a little differently.

The [charter](../../charter.md) says Foundry should run existing tools rather than replace them (principle 4), give one command that checks everything (G2), never show a check that did not run as passed (G2), and give clear feedback on how to fix each problem (G3).

DES-0001 defines the parts this design builds on:

- the `foundry.toml` config file and how rule levels (`allow`, `warn`, `deny`) are set;
- the check engine, with one result per enabled rule and the statuses `passed`, `failed`, `error` and `not-run`;
- the diagnostic model (rule id, level, message, optional location, optional help, optional `output` for tool text);
- exceptions, and how they match diagnostics;
- exit codes (0, 1, 2) and the human and JSON output formats;
- how the workspace root is found from `--manifest-path` or the current directory.

This design covers three rules: `tool.fmt`, `tool.clippy` and `tool.test`. Each one runs a single existing cargo command and turns its result into a Foundry result.

Facts about these tools that shaped this design:

- `cargo fmt --all -- --check` exits with 0 when all code is formatted and with a non-zero code when it is not, or when rustfmt cannot parse a file. It writes the differences to stdout. With `--check` it does not change any files.
- `cargo clippy ... -- -D warnings` exits with a non-zero code when any warning or error is found, and also when the code does not compile. It writes its messages to stderr.
- `cargo test` exits with a non-zero code (usually 101) when a test fails or the code does not compile. Test results go to stdout and compiler messages go to stderr.
- When a child of cargo (rustc, a test binary) crashes or is killed, cargo reports it and exits with a non-zero code.
- When rustfmt or Clippy is not installed, `cargo fmt` and `cargo clippy` also exit with a non-zero code. The exit code alone cannot tell "not installed" apart from "found problems".
- `cargo clippy` and `cargo test` create `Cargo.lock` when it is missing and update it when it no longer matches the manifests.
- When cargo runs an external subcommand such as `cargo foundry`, it sets the `CARGO` environment variable to the path of the cargo binary that started it.

## 2. Problem Definition (Required)

Formatting, lint and test gates are set up outside any shared policy. This causes four problems:

1. **Weakening goes unnoticed.** Removing `-D warnings` from a CI script, or deleting the test step, is an ordinary edit to an ordinary file. Nothing marks it as a change to a rule (principle 8).
2. **Results are not shown in one place.** A person or agent has to run several commands and read several outputs to learn whether a change is acceptable. There is no single result that a machine can read.
3. **"Did not run" looks like "passed".** A script that skips Clippy because it is not installed, or a hook that is turned off, often leaves no trace. This breaks G2.
4. **Local and CI commands differ.** Developers run different flags locally than CI does, so a change passes locally and fails in CI.

This affects every Foundry user, because these three gates are the baseline that every other rule assumes. It matters now because the MVP check engine (DES-0001) needs real rules to run, and these three are the most widely used.

### 2.1 Goals (Required)

- Run rustfmt, Clippy and the test suite through `cargo foundry check`, using the same fixed, documented commands locally and in CI.
- Decide `passed`, `failed` and `error` the same way every time, and never report `passed` unless the tool ran and succeeded.
- Give a short, useful diagnostic for every failure: what failed, the last part of the tool's output, and the command to run to fix it or see more.
- Put these gates under `foundry.toml`, so that turning them down is a visible policy change that `integrity.policy-weakening` can catch.
- Respect the project's own tool settings (`rustfmt.toml`, `clippy.toml`, `[lints]` in `Cargo.toml`) and environment.

### 2.2 Non-goals

- Reimplementing formatting, linting or testing.
- One diagnostic per lint, test or file, with file and line locations. That needs structured tool output (see 4.4) and is left to a later design.
- Custom commands, extra flags or other runners (for example `cargo-nextest`) for these rules.
- Timeouts for tool commands. CI job timeouts apply. See Open Questions.
- Handling Ctrl-C. DES-0001 lists this as a non-goal and keeps the default behavior: Foundry and the tool it started stop, and no report is printed.
- Detecting weakening inside source code or tool config, such as new `#[allow(...)]`, `#[ignore]`, `#[rustfmt::skip]`, deleted tests, or edits to `clippy.toml`, `[lints]` or `.cargo/config.toml`.
- Running the tools in parallel, incremental runs (`--changed`), and SARIF output.
- Sandboxing the code that builds and tests run.

## 3. Solution (Required)

### 3.1 Overview

Each of the three rules runs one cargo command:

| Rule ID | Command | Default level |
|---|---|---|
| `tool.fmt` | `cargo fmt --all -- --check` | `deny` |
| `tool.clippy` | `cargo clippy --workspace --all-targets -- -D warnings` | `deny` |
| `tool.test` | `cargo test --workspace` | `deny` |

For each enabled rule, Foundry:

1. checks that the tool is installed (rustfmt and Clippy only);
2. runs the command in the workspace root, with no input and with its output captured;
3. maps the result: exit code 0 is `passed`, any other exit code is `failed`, and failing to start or finish is `error`;
4. on `failed`, builds one diagnostic that holds a summary, the last part of the output and a fix hint.

The commands cannot be changed in `foundry.toml`. A project can only change each rule's level, so every level change is a change to `foundry.toml`, which `integrity.policy-weakening` compares against the base ref.

Foundry's value here is not the checks themselves. It is the fixed command under a reviewed policy file, one combined result, a clear split between `failed` and `error`, and short fix hints.

### 3.2 Detailed design (Required)

#### 3.2.1 Configuration

```toml
schema-version = 1

[rules]
"tool.fmt" = "deny"
"tool.clippy" = "warn"
"tool.test" = { level = "deny" }
```

- Each rule takes either a level string or a table. In the table form, `level` is required and is the only allowed key, because these rules have no parameters. A table without `level` (for example `{}`) or with any other key is a config error (exit 2).
- A rule that is not listed uses its default level, `deny`.
- `allow` turns the rule off. Its probe and command are not run. As the shared spec says, only enabled rules produce results. DES-0001 lists disabled rules under `disabled` (DES-0001 R-032).
- An `[[exceptions]]` entry whose `rule` is `tool.fmt`, `tool.clippy` or `tool.test` is a config error. These rules produce diagnostics without a file location, so a path-based exception could never match one. Accepting it would suggest the gate has been relaxed when it has not. To relax a tool gate, a project uses that tool's own mechanisms in code (`#[allow(clippy::...)]`, `#[rustfmt::skip]`, `#[ignore]`), which are visible in review, or lowers the rule level in `foundry.toml`.

DES-0001 defines both parts of this: a diagnostic without a location never matches any exception (DES-0001 R-043), and these rules declare that they never produce locations and do not accept exceptions, so config validation rejects such an exception with exit 2 (DES-0001 R-023, R-063).

#### 3.2.2 Which cargo, where, and with what environment

- **Cargo binary.** If the `CARGO` environment variable is set and non-empty, Foundry uses that path. Otherwise it uses `cargo` from `PATH` (DES-0001 R-006). DES-0001's workspace-root discovery uses the same program. Under `cargo foundry`, this is the same cargo and toolchain the user called, including rustup overrides such as `rust-toolchain.toml` and `RUSTUP_TOOLCHAIN`.
- **Working directory.** This is the workspace root: the directory that contains the root `Cargo.toml`, as found by DES-0001. It is the same whether Foundry was started from a member crate or with `--manifest-path`. The commands are passed exactly as listed in 3.1. Foundry does not add `--manifest-path`; the working directory selects the workspace.
- **Environment.** The child inherits Foundry's environment unchanged, with one exception: Foundry sets `CARGO_TERM_COLOR=never` so that output has no color codes. Foundry does not set or remove `RUSTFLAGS`, `CARGO_TARGET_DIR`, `CARGO_NET_OFFLINE` or anything else. Changing them would make Foundry's results differ from the user's own `cargo` runs and would throw away the build cache.
- **Input.** The child's stdin is connected to nothing (null), so a tool can never wait for input.
- **Network.** Foundry adds no network access. Cargo may still download dependencies that are not cached, as it does for any `cargo` command. Projects that must run offline set `CARGO_NET_OFFLINE=true` or vendor their dependencies, and Foundry passes that setting through.
- **Files that may change.** Foundry never passes an argument that tells a tool to change sources: there is no `--fix`, and `fmt` always runs with `--check`. Cargo itself may still create or update `Cargo.lock`, and build scripts and tests may write files. Foundry cannot prevent this.

#### 3.2.3 Order and independence

The enabled tool rules run one after another, in DES-0001's ascending rule-ID order: `tool.clippy`, `tool.fmt`, `tool.test`. A failed or errored rule does not stop the later ones, so one run reports every problem (G2). The rules do not run in parallel. Clippy and the tests share cargo's build directory lock, so parallel runs would mostly wait on each other, and the output would mix.

#### 3.2.4 Deciding passed, failed and error

| Situation | Status |
|---|---|
| Install probe cannot start or exits with a non-zero code (rustfmt or Clippy only, see below) | `error`; the main command is not run |
| The command cannot be started (cargo not found, no permission, other OS error) | `error` |
| Cargo itself was terminated by a signal, so there is no exit code | `error` |
| Foundry cannot read the child's output or wait for it | `error` |
| Exit code 0 | `passed` |
| Any non-zero exit code | `failed` |

**Install probe.** Before running `tool.fmt` or `tool.clippy`, Foundry runs `cargo fmt --version` or `cargo clippy --version`, with the same cargo, working directory and environment. If the probe fails, the rule is `error`. Its `RuleError.help` (the result's `error-help` field, DES-0001 3.2.3) says how to install the tool: "rustfmt is not installed for this toolchain. Install it with `rustup component add rustfmt`." (or `rustup component add clippy`). `tool.test` needs no probe, because `cargo test` is part of cargo. If cargo is missing, the command cannot start, which is already `error`.

**Compile errors are `failed`, not `error`.** When the code does not compile, Clippy and the tests ran and found a real problem in the code, and the fix is in the code. `error` is for cases where Foundry could not get an answer at all.

**Crashes of child processes are `failed`.** If a test binary or rustc crashes or is killed (for example by the out-of-memory killer), cargo reports it and exits with a non-zero code, so the rule is `failed`. This still fails the check with exit 1.

**When unsure, report error.** Any outcome not listed in the table is `error`. Only exit code 0 produces `passed`.

To make the read and wait failures testable, foundry-core runs commands through a small process-runner interface that tests can replace.

#### 3.2.5 Output capture and diagnostics

Foundry captures stdout and stderr separately. It reads both streams at the same time until each reaches end-of-file (for example with `Command::output()` or one reader thread per stream). Reading one stream after the other can deadlock: the child blocks when the other pipe's buffer fills. An implementation may keep only a bounded buffer per stream, as long as the tail it builds is the same as the algorithm below gives.

Nothing from the child is written to Foundry's stdout or stderr while it runs. This keeps `--format json` output a single valid JSON document.

When a rule fails, Foundry builds exactly one diagnostic:

- **Rule id and level:** taken from the rule.
- **Message:** only the one-line summary `` `<command>` exited with code N ``, for example `` `cargo test --workspace` exited with code 101 ``.
- **Output:** the output tail, in the diagnostic's `output` field (DES-0001 3.2.3): a `stdout:` block, then a blank line, then a `stderr:` block. Each block is the line `stdout:` or `stderr:` followed by that stream's tail from the algorithm below. A block is left out when its stream is empty after step 3 below. If both are left out, `output` is `null`.
- **Location:** none (`null`). The tools report many files, and the details are in the tail.
- **Help:**
  - `tool.fmt`: "Run `cargo fmt --all` to format the code, then run `cargo foundry check` again."
  - `tool.clippy`: "Fix the errors and warnings shown above. Some can be fixed with `cargo clippy --fix`. Run `cargo clippy --workspace --all-targets -- -D warnings` to see the full output."
  - `tool.test`: "Fix the failing tests or build errors shown above. Run `cargo test --workspace` to see the full output."

An `error` result returns a `RuleError` (DES-0001 3.2.3): `reason`, for example "could not start `/x/cargo`: No such file or directory", and `help`, a hint on how to fix it. They are shown as the result's `error` and `error-help` fields, and the result has no diagnostics.

**Tail algorithm.** Applied to each stream separately:

1. Decode the bytes as UTF-8, replacing invalid sequences with U+FFFD.
2. Remove escape sequences: CSI (`ESC [`, then parameter bytes, up to and including a final byte in `0x40`–`0x7E`), OSC (`ESC ]` up to and including `BEL` or `ESC \`), and any other `ESC` together with the one character after it. A lone `ESC` at the end is removed. This is needed even with `CARGO_TERM_COLOR=never`, because some test binaries print colors or links themselves.
3. Replace `\r\n` with `\n`, then replace each remaining `\r` with `\n`. Remove all other control characters except `\n` and `\t`.
4. Split into lines at `\n`. A final `\n` does not start a new, empty line.
5. Keep only the last 40 lines.
6. While the kept lines, joined with `\n`, are longer than 4096 bytes and more than one line is left, drop the first line.
7. If one line is left and it is still longer than 4096 bytes, keep only its end: the longest suffix of at most 4096 bytes that starts at a character boundary.
8. Let N be the number of lines dropped in steps 5 and 6. If N ≥ 1, the block starts with the line `[... N earlier lines omitted ...]`. If step 7 cut a line, the next line is `[... line truncated to last 4096 bytes ...]`.

The marker lines are not counted in the 40-line and 4096-byte limits.

The tail is short on purpose. It is enough to show the failing test, the first lints or the formatting diff, without filling an agent's context or a CI log. The help text always gives the exact command that shows the full output.

Foundry decides the status the same way every time from the tool's exit code. The tool's own result can still vary, for example with flaky tests or different `RUSTFLAGS`. The output text can also vary, because it may contain timings or absolute paths. This varying text sits only in `output`, which DES-0001 R-055 leaves out of its byte-identical rule. Tools reading the JSON output should rely on `status`, not on the `output` text.

#### 3.2.6 Progress

In human format, Foundry prints one line to stderr before each tool command starts, for example `Running tool.test: cargo test --workspace`. Without it, a long test run looks frozen. In JSON format, Foundry prints no progress lines.

#### 3.2.7 Example

Human output, in the DES-0001 layout, with the other rules set to `allow` as in the Section 5 fixtures. The `Running` lines go to stderr. The rest goes to stdout.

```text
Running tool.clippy: cargo clippy --workspace --all-targets -- -D warnings
Running tool.fmt: cargo fmt --all -- --check
Running tool.test: cargo test --workspace

PASS   tool.clippy                 (deny)
PASS   tool.fmt                    (deny)
FAIL   tool.test                   (deny)  1 violation
  deny: `cargo test --workspace` exited with code 101
    stdout:
    [... 112 earlier lines omitted ...]
    ---- parser::tests::rejects_empty stdout ----
    thread 'parser::tests::rejects_empty' panicked at src/parser.rs:88:9:
    assertion failed: parse("").is_err()
    failures:
        parser::tests::rejects_empty
    test result: FAILED. 41 passed; 1 failed; 0 ignored
    help: Fix the failing tests or build errors shown above. Run `cargo test --workspace` to see the full output.
  more: cargo foundry explain tool.test
disabled: arch.crate-dependency, integrity.policy-weakening
  note: integrity.policy-weakening is disabled: policy changes are not checked

Result: FAILED. deny: 1 failed.
```

JSON fragment (one result, with the fields defined in DES-0001 3.2.4):

```json
{
  "rule": "tool.test",
  "level": "deny",
  "status": "failed",
  "error": null,
  "error-help": null,
  "notes": [],
  "diagnostics": [
    {
      "rule": "tool.test",
      "level": "deny",
      "message": "`cargo test --workspace` exited with code 101",
      "location": null,
      "help": "Fix the failing tests or build errors shown above. Run `cargo test --workspace` to see the full output.",
      "output": "stdout:\n[... 112 earlier lines omitted ...]\n---- parser::tests::rejects_empty stdout ----\n...",
      "excepted": null
    }
  ]
}
```

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | When `tool.fmt` is enabled, Foundry MUST run exactly `cargo fmt --all -- --check`, with no added or removed arguments. | One fixed command that can only be turned down through `foundry.toml`, so level changes are visible. | T-002 |
| R-002 | When `tool.clippy` is enabled, Foundry MUST run exactly `cargo clippy --workspace --all-targets -- -D warnings`, with no added or removed arguments. | As R-001. `-D warnings` makes every warning block the change. | T-002 |
| R-003 | When `tool.test` is enabled, Foundry MUST run exactly `cargo test --workspace`, with no added or removed arguments. | As R-001. | T-002 |
| R-004 | Foundry MUST run each tool command and install probe with the workspace root as its working directory, wherever Foundry was started from. | Commands must cover the whole workspace and pick up root-level tool settings. | T-002, T-003 |
| R-005 | Foundry MUST use the cargo binary named by the `CARGO` environment variable when it is set and non-empty, and `cargo` from `PATH` otherwise (DES-0001 R-006). | Uses the same cargo and toolchain the user called. | T-002, T-004 |
| R-006 | Foundry MUST pass its own environment to tool commands and probes unchanged, except that it MUST set `CARGO_TERM_COLOR=never`. | The user's flags and toolchain settings apply as in their own runs. Color codes would make the captured output hard to read. | T-002 |
| R-007 | Foundry MUST connect each tool command's stdin to null. | A tool must never wait for input in CI or under an agent. | T-002 |
| R-008 | Foundry MUST report a tool rule as `passed` only when its command ran and exited with code 0. | A check that did not complete must never look passed (G2). | T-005, T-010, T-011, T-012, T-013 |
| R-009 | Foundry MUST report a tool rule as `failed`, with exactly one diagnostic, when its command exits with a non-zero code. | The tool ran and found a problem, including compile errors. | T-001, T-006, T-007, T-008 |
| R-010 | Before running the main command of `tool.fmt` or `tool.clippy`, Foundry MUST run `cargo fmt --version` or `cargo clippy --version`. | The exit code alone cannot tell "not installed" apart from "found problems". | T-002 |
| R-011 | When an install probe cannot start or exits with a non-zero code, Foundry MUST report the rule as `error`. | Foundry has no answer for that rule. | T-010, T-011, T-012 |
| R-012 | When an install probe fails, Foundry MUST NOT run that rule's main command. | Its result could not be told apart from "found problems". | T-010, T-011 |
| R-013 | The `RuleError.help` of a probe `error` (shown as `error-help`, DES-0001 R-034) MUST name the install command: `rustup component add rustfmt` for `tool.fmt`, `rustup component add clippy` for `tool.clippy`. | Tells the user how to fix the environment (G3). | T-010, T-011 |
| R-014 | Foundry MUST report a tool rule as `error` when its command cannot be started, or when cargo is terminated by a signal and has no exit code. | Foundry has no answer. When unsure, report error. | T-012, T-013 |
| R-015 | Foundry MUST report a tool rule as `error` when it cannot read the command's output or wait for it to end. | As R-014. | T-023 |
| R-016 | A `failed` diagnostic's `message` MUST be only the summary `` `<command>` exited with code N ``. Its `output` MUST hold the output tail blocks (Section 3.2.5), and its `help` MUST be the rule's help text from Section 3.2.5. | Gives what failed, why and how to fix it (G3). | T-001, T-006, T-007 |
| R-017 | A `failed` diagnostic from a tool rule MUST NOT have a location. | The tools report many files, so one location would mislead. | T-001, T-006, T-007 |
| R-018 | Foundry MUST build each stream's output tail with the tail algorithm in Section 3.2.5. | Keeps output short, readable, safe to put in JSON, and the same across implementations. | T-014 |
| R-019 | Foundry MUST read a command's stdout and stderr at the same time until both reach end-of-file. | Reading them one after the other can deadlock the child. | T-022 |
| R-020 | Foundry MUST NOT write tool command output to its own stdout or stderr while the command runs. | Keeps JSON output valid. Output appears only inside the diagnostics' `output` fields. | T-015 |
| R-021 | Foundry MUST run the enabled tool rules one after another, in DES-0001's ascending rule-ID order: `tool.clippy`, `tool.fmt`, `tool.test`. | A predictable order, the same as for every other rule (DES-0001 3.2.3). | T-002, T-016 |
| R-022 | Foundry MUST run each enabled tool rule whatever the result of the earlier ones. | One run reports every problem (G2). | T-010, T-016 |
| R-023 | Foundry MUST NOT start a tool rule's probe or command when the rule's level is `allow`. | A disabled rule must cost nothing. | T-017 |
| R-024 | Foundry MUST treat any key other than `level` in a tool rule's table as a config error. | There are no parameters, so a stray key is most likely a mistake, or an attempt to change the command. | T-018 |
| R-025 | Foundry MUST treat a tool rule's table that has no `level` key as a config error. | Avoids guessing between the default and an error. | T-018 |
| R-026 | Foundry MUST treat an `[[exceptions]]` entry whose `rule` is `tool.fmt`, `tool.clippy` or `tool.test` as a config error, with a message saying that the rule does not accept exceptions (DES-0001 R-023, R-063). | Such an exception could never match a diagnostic and would only suggest a gate was relaxed. | T-019 |
| R-027 | Foundry MUST NOT pass any argument that tells a tool to change source files. | Checking must not change the code under review. | T-002, T-020 |
| R-028 | In human format, Foundry MUST print one line to stderr naming the rule and command before each tool command starts. | Long test runs should not look frozen. | T-021 |
| R-029 | In JSON format, Foundry MUST NOT print progress lines. | Keeps machine output clean. | T-021 |
| R-030 | `cargo foundry explain tool.clippy` and `cargo foundry explain tool.test` MUST state that these rules compile and run project code and must not be used on untrusted code outside a sandbox. | Users must know the risk before running Foundry on code they did not write. | T-024 |

### 3.4 Compatibility and migration

- These are new rules, so no existing Foundry behavior changes.
- Projects that already run these commands in CI can replace those steps with `cargo foundry check`, or keep both. Running both is safe but slower.
- Existing tool settings (`rustfmt.toml`, `.rustfmt.toml`, `clippy.toml`, `[lints]`, `[workspace.lints]`) keep working, because Foundry passes no lint or style options other than `-D warnings`.
- **Existing problems.** All three rules default to `deny`. A project with existing Clippy warnings or failing tests will fail as soon as it adopts Foundry. To adopt step by step (G5), it can set `"tool.clippy" = "warn"` in its first `foundry.toml`. Because `foundry.toml` is absent at the base ref, adding it is not reported as a weakening. Raising the level to `deny` later is a strengthening. At `warn`, new warnings do not fail either. Only a future baseline (principle 10) would block new warnings while allowing existing ones.
- **Toolchain upgrades.** A new Clippy version can add lints and turn a passing project into a failing one. This is expected, and Foundry passes it through unchanged. Projects pin their toolchain with `rust-toolchain.toml`, which Foundry respects through R-005 and R-006.
- **Changing the commands later.** Any future change to the commands, or the addition of parameters, needs a new design and must say how `integrity.policy-weakening` treats it.

### 3.5 Security and risk

- **Running project code.** `cargo clippy` and `cargo test` compile and run project code, including build scripts, procedural macros and tests. This is the same risk as running cargo yourself, and Foundry adds none. Running Foundry on untrusted code is unsafe without a sandbox. `cargo foundry explain` says so (R-030).
- **Which cargo runs.** Whoever controls `CARGO` or `PATH` controls which binary runs. This is the same as running cargo yourself. Foundry trusts the caller's environment and does not try to protect against it.
- **Weakening outside `foundry.toml`.** These gates can still be weakened without touching `foundry.toml`, and Foundry does not detect it (principle 11):
  - adding `#[allow]` or `#[ignore]`, deleting tests, or editing `clippy.toml`, `[lints]` or `rustfmt.toml`;
  - `.cargo/config.toml`: an `[alias]` such as `clippy = "check"` replaces the Clippy command, and `[build] rustflags` or `[env]` can change how code is built;
  - `--cap-lints=allow` in `rustflags` or in `RUSTFLAGS` in CI, which silences every Clippy lint;
  - removing the `cargo foundry check` step from CI.

  Edits to files in the repository appear in the diff for code review. CI environment changes may not. A later design may cover some of these.
- **Hangs.** A test that never ends blocks the check until the CI timeout. No timeout is part of the MVP. See Open Questions.
- **Large output.** A test suite can print a lot. Foundry reads both streams at the same time (R-019) and may keep only a bounded buffer per stream.
- **Secrets in output.** The tail may contain whatever the tools printed, including values from the environment printed by tests. Foundry shows no more than the tools themselves would show in a CI log.
- **Misread status.** Showing `passed` for a run that did not finish would be the worst failure. R-008, R-011, R-014 and R-015 make every unclear case `error`.

## 4. Alternatives Considered (Required)

### 4.1 Use an existing tool: plain CI scripts, Makefiles, `just`, `cargo-make`, `cargo xtask`, pre-commit hooks

- **Description:** Keep running the three commands from whatever task runner the project already uses, and do not add them to Foundry.
- **Pros:** No new code. These tools are well known and flexible, and many projects already use them.
- **Cons:**
  - The commands live in general-purpose files, so removing `-D warnings` or a test step is not marked as a policy change and is not caught by `integrity.policy-weakening`.
  - There is no shared result model or JSON output to combine with Foundry's other rules.
  - Steps that are skipped, or tools that are missing, are often silent.
  - Every project sets them up differently.
- **Why rejected:** These tools fail G2 and principle 8 for these gates. Foundry does not replace them. They remain the right place to call `cargo foundry check`.

### 4.2 Reimplement the checks inside Foundry

- **Description:** Format-check, lint and run tests through library APIs, for example by linking rustfmt or using rustc driver APIs.
- **Pros:** Full control over output, so every diagnostic could have a file and line.
- **Cons:** Large and fragile (the rustc APIs are unstable), behind the real tools, and possibly different from what developers see locally. Project tool settings might stop working.
- **Why rejected:** This breaks principle 4 and the charter's "not a replacement for Cargo, Clippy, rustfmt".

### 4.3 Commands or arguments set in `foundry.toml`

- **Description:** Let each rule take an `args` or `command` parameter, for example to use `cargo nextest run` or to add `--features`.
- **Pros:** Fits more projects, for example those that need feature flags or nextest.
- **Cons:** Every argument edit becomes a possible quiet weakening. `integrity.policy-weakening` would have to understand the meaning of any command line, which it cannot do reliably. Results would also differ more between projects.
- **Why rejected:** Rejected for the MVP. Fixed commands keep weakening detection simple and exact. A later design may add a small, typed set of options, for example `features` or `runner = "nextest"`, that the weakening rule can compare.

### 4.4 Parse structured tool output for one diagnostic per problem

- **Description:** Use `cargo clippy --message-format=json` and libtest's JSON output to report each lint or failing test with a file and line, so path-based exceptions could apply.
- **Pros:** More precise feedback (G3), and exceptions per file.
- **Cons:** libtest JSON output is unstable and nightly-only. rustfmt has no stable machine-readable check output. Clippy JSON alone would make the three rules behave differently. Per-lint exceptions would duplicate Clippy's own `#[allow]`.
- **Why rejected:** Rejected for the MVP because of the unstable formats and the extra size. It is a good candidate for a later design, starting with Clippy.

### 4.5 Run the tools in parallel

- **Description:** Start fmt, Clippy and the tests at the same time.
- **Pros:** Could be faster on large machines.
- **Cons:** Clippy and the tests share cargo's build lock, so the gain is small. Output and timing become harder to read and to reason about.
- **Why rejected:** The gain is not worth the complexity. Running one after another is simpler and predictable.

### 4.6 Do nothing

- **Description:** Leave formatting, lint and test gates out of Foundry. Foundry would check only architecture and policy integrity.
- **Why rejected:** "One command to check everything" (G2) would not hold. These gates are the ones agents most often weaken, for example by removing `-D warnings` or skipping tests, and principle 8 would not cover them. Users would still need separate scripts, with all the problems in Section 2.

## 5. Testing (Required)

**Fixtures.** Each fixture workspace is copied to a new temporary directory before the test runs. Each has its own `[workspace]` table, and the fixture directory is listed in Foundry's own `workspace.exclude`. This stops nested cargo from finding Foundry's workspace, and keeps the deliberately broken fixtures out of Foundry's own fmt and Clippy gates.

**Fake cargo.** Some tests use a fake cargo: a small script, pointed to by `CARGO` or placed first on `PATH`. For `fmt`, `clippy` and `test` calls (including `--version`), it records its arguments, working directory, environment and stdin to a file, then behaves as the test needs: it exits with a given code, prints given output, or kills itself. By default `fmt --version` and `clippy --version` exit with 0. Every other subcommand (for example `metadata` or `locate-project`, used by other rules or by root discovery) is passed to the real cargo, whose path the test gives in an environment variable. Assertions about recorded calls look only at `fmt`, `clippy` and `test` calls.

Unless a test says otherwise, fake-cargo fixtures use this `foundry.toml`, so that only the tool rules run:

```toml
schema-version = 1
[rules]
"arch.crate-dependency" = "allow"
"integrity.policy-weakening" = "allow"
```

Tests that need a signal run on Unix only.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | Unformatted code fails | Given a fixture with one badly formatted file and default tool levels, when `cargo foundry check` runs | `tool.fmt` is `failed` with one diagnostic. Its `message` is `` `cargo fmt --all -- --check` exited with code N ``, its `output` shows the diff, the help is the `tool.fmt` text, and there is no location. Exit code 1. | R-009, R-016, R-017 |
| T-002 | Exact commands, cwd, env and stdin | Given a fake cargo via `CARGO`, with `FOO=bar`, `RUSTFLAGS=-Cdebuginfo=0` and `CARGO_TERM_COLOR=always` set, when check runs | The recorded calls are `clippy --version`, `clippy --workspace --all-targets -- -D warnings`, `fmt --version`, `fmt --all -- --check`, `test --workspace`, in that order. The cwd of each is the workspace root. `FOO` and `RUSTFLAGS` are unchanged. `CARGO_TERM_COLOR=never`. Reading stdin returns end-of-file at once. | R-001, R-002, R-003, R-004, R-005, R-006, R-007, R-010, R-021, R-027 |
| T-003 | Started from a member crate | Given a fake cargo, when check runs with the cwd in `crates/member`, and again with `--manifest-path crates/member/Cargo.toml` from elsewhere | In both runs, every recorded cwd is the workspace root. | R-004 |
| T-004 | No `CARGO` variable | Given a fake `cargo` first on `PATH`, when the `cargo-foundry` binary is run directly with `CARGO` removed from its environment (`env_remove("CARGO")`, because `cargo test` sets it) | The fake on `PATH` records all `fmt`, `clippy` and `test` calls. | R-005 |
| T-005 | Clean workspace passes | Given a formatted, warning-free fixture with passing tests, when check runs | All three tool rules are `passed`. Exit code 0. | R-008 |
| T-006 | Clippy warning fails | Given a fixture with an unused variable, when check runs | `tool.clippy` is `failed`, the message is the one-line summary, `output` contains the warning text, the help is the `tool.clippy` text, and there is no location. Exit code 1. | R-009, R-016, R-017 |
| T-007 | Failing test fails | Given a fixture with one failing test, when check runs | `tool.test` is `failed`, the message is the one-line summary, `output` contains the failing test's name, the help is the `tool.test` text, and there is no location. Exit code 1. | R-009, R-016, R-017 |
| T-008 | Compile error is failed, not error | Given a fixture that does not compile, when check runs | `tool.clippy` and `tool.test` are both `failed`, not `error`. Exit code 1. | R-009 |
| T-009 | Warn level reports but passes | Given `"tool.clippy" = "warn"` and a fixture with a Clippy warning, when check runs | `tool.clippy` is `failed` with a warn-level diagnostic. Exit code 0. | DES-0001 R-049 |
| T-010 | rustfmt missing | Given a fake cargo where `fmt --version` exits with 1, when check runs | `tool.fmt` is `error`, its `error-help` names `rustup component add rustfmt`, and `fmt --all -- --check` is never recorded. `clippy` and `test` are still recorded. Exit code 1. | R-008, R-011, R-012, R-013, R-022 |
| T-011 | Clippy missing | Given a fake cargo where `clippy --version` exits with 101, when check runs | `tool.clippy` is `error`, its `error-help` names `rustup component add clippy`, and the main Clippy command is never recorded. Exit code 1. | R-008, R-011, R-012, R-013 |
| T-012 | Cargo cannot be started | A foundry-core test runs the three tool rules through the library API with a given workspace root and cargo path `/nonexistent/cargo` (this must be a library test: DES-0001 root discovery uses the same `$CARGO`, so through the CLI the run exits 2 first, DES-0001 R-005) | All three tool rules are `error`, each `RuleError.reason` names the path, each has no diagnostics, and none is `passed`. | R-008, R-011, R-014 |
| T-013 | Cargo killed by a signal (Unix) | Given a fake cargo that sends itself SIGKILL on `test --workspace`, when check runs | `tool.test` is `error`, not `failed` or `passed`. Exit code 1. | R-008, R-014 |
| T-014 | Tail algorithm | foundry-core tests of the tail function, plus one end-to-end run with `--format json` and a fake that exits with 1, whose tail must appear in the diagnostic's `output` as `stdout:` and `stderr:` blocks. Cases: (a) 10,000 short lines; (b) CSI color codes, an OSC 8 link ended by `ESC \`, an OSC ended by `BEL`, and a two-byte `ESC x`; (c) invalid UTF-8 bytes; (d) one 10 KB line only; (e) progress text with lone `\r`; (f) `a\nb\n`; (g) 30 lines of 200 bytes | (a) first line is `[... 9960 earlier lines omitted ...]`, then exactly the last 40 lines. (b) no escape sequences remain and the visible text is kept. (c) valid UTF-8 with U+FFFD in place of the bad bytes. (d) `[... line truncated to last 4096 bytes ...]`, then the last ≤ 4096 bytes, starting at a character boundary. (e) each `\r` became a line break. (f) exactly two lines, no marker. (g) lines dropped until the rest fits in 4096 bytes, with the matching N. In every case the content without markers has at most 40 lines and 4096 bytes. | R-018 |
| T-015 | JSON output stays clean | Given a fake cargo that prints text on stdout and stderr and exits with 1, when check runs with `--format json` | Foundry's stdout parses as exactly one JSON document. The fake's text appears only inside diagnostics' `output` fields, and each `message` is the one-line summary. Foundry's stderr does not contain the fake's text. | R-016, R-020 |
| T-016 | Earlier failure does not stop later rules | Given a fake cargo where `clippy --workspace --all-targets -- -D warnings` exits with 1, when check runs | `fmt` and `test` are still recorded after `clippy`, in that order, and all three results are reported. | R-021, R-022 |
| T-017 | Disabled rules do not run | Given `"tool.fmt"`, `"tool.clippy"` and `"tool.test"` all set to `"allow"` and a fake cargo, when check runs | None of `fmt --version`, `fmt --all -- --check`, `clippy --version`, the Clippy command or `test --workspace` is recorded. The rules are shown as DES-0001 specifies for disabled rules. | R-023 |
| T-018 | Bad rule table rejected | Given `"tool.clippy" = { level = "deny", args = "--lib" }`, and in a second run `"tool.test" = {}`, when check runs | Each run reports a config error: the first names the key `args`, the second says `level` is missing. No tool command is recorded. Exit code 2. | R-024, R-025 |
| T-019 | Exception on a tool rule rejected | Given an `[[exceptions]]` entry with `rule = "tool.test"`, `path = "**"` and a reason, when check runs | A config error says `tool.test` does not accept exceptions. Exit code 2. | R-026 |
| T-020 | Check does not change files | Given the unformatted fixture from T-001, with a committed, current `Cargo.lock` and no build scripts, when check runs | Hashes of all files outside `target/`, including `Cargo.lock`, are the same before and after. | R-027 |
| T-021 | Progress lines | Given a fake cargo, when check runs in human format and again with `--format json` | In human format, stderr has `Running tool.clippy: cargo clippy --workspace --all-targets -- -D warnings`, then `Running tool.fmt: cargo fmt --all -- --check`, then `Running tool.test: cargo test --workspace`, each before that command's result. In JSON format, stderr has no `Running` lines. | R-028, R-029 |
| T-022 | Large output does not deadlock | Given a fake cargo that, on `test --workspace`, writes 2 MB to stderr, then one line to stdout, and exits with 1, when check runs | The run finishes within the test timeout. `tool.test` is `failed`, the `stdout:` block of `output` holds the line, and the `stderr:` block follows the tail limits. | R-019 |
| T-023 | Read or wait failure | A foundry-core test with a replaced process runner that returns an error when reading output, and in a second case when waiting for the child | The tool rule is `error` in both cases, never `passed` or `failed`. | R-015 |
| T-024 | Explain warns about untrusted code | When `cargo foundry explain tool.clippy` and `cargo foundry explain tool.test` run | Each output states that the rule compiles and runs project code and must not be used on untrusted code outside a sandbox. | R-030 |

## 6. FAQ

**Q: Why do compile errors make Clippy and tests `failed` and not `error`?**

A: See 3.2.4.

**Q: Does Foundry use my `rustfmt.toml`, `clippy.toml` and `[lints]`?**

A: Yes. Foundry runs the normal commands in the workspace root, so the tools find their settings as usual. The only option Foundry adds is the `-D warnings` that is part of the fixed Clippy command.

**Q: Why not add `--offline` or `--locked`?**

A: Foundry wants its commands to match the user's own cargo runs, and those flags would change cargo's behavior and could break valid setups. Projects that want offline runs can set `CARGO_NET_OFFLINE=true` in CI. A check that `Cargo.lock` is up to date could be a later rule. Without `--locked`, cargo may create or update `Cargo.lock` (3.2.2).

**Q: Where is the full output?**

A: The help text gives the exact command, and running it shows the full output. Foundry keeps only a short tail so that output stays readable for people and agents.

## 7. Open Questions

- Should tool commands have an optional timeout, and should a timeout count as `error`? — maintainers
- Should a later design add typed options (features, `runner = "nextest"`) that `integrity.policy-weakening` can compare? — maintainers
- Should Clippy's JSON messages be parsed into one diagnostic per lint, with locations, before the other tools support it? — maintainers

## 8. Decision (Required)

- **Outcome:**
- **Date:**
- **Decided by:**
- **Rationale:**
- **Conditions / follow-ups:**
