//! The text printed by `cargo foundry explain` for the tool rules.

use crate::rule::{DocSection, RuleDoc};

/// How every tool rule runs its command (DES-0003 3.2.2 to 3.2.5).
const HOW_IT_RUNS: &str = r#"
The command runs in the workspace root, with the cargo that started Foundry (`$CARGO`, or
`cargo` from `PATH`), the caller's environment plus `CARGO_TERM_COLOR=never`, and no
input. Exit code 0 passes. Any other exit code, including for a compile error, fails with
one diagnostic that holds the end of the tool's output. If the command cannot be started
or finished, the result is `error`, never `passed`. The command is fixed: `foundry.toml`
can only change the rule's level, so relaxing this gate is a visible policy change. The
project's own tool settings still apply."#;

/// The safety warning for rules that build and run project code (DES-0003 R-030).
const UNTRUSTED_CODE: &str = r#"
This rule compiles and runs project code, including build scripts and procedural macros.
Do not use it on untrusted code outside a sandbox."#;

pub(super) static CLIPPY_DOC: RuleDoc = RuleDoc {
    summary: "Clippy must report no warnings or errors.",
    purpose: r#"
Runs `cargo clippy --workspace --all-targets -- -D warnings` and fails when it exits with
a non-zero code: when Clippy finds any warning or error, or the code does not compile.
Before that, Foundry runs `cargo clippy --version`. If Clippy is not installed, the result
is `error` with an install hint, and the main command is not run."#,
    sections: &[
        DocSection {
            title: "How it runs",
            body: HOW_IT_RUNS,
        },
        DocSection {
            title: "Safety",
            body: UNTRUSTED_CODE,
        },
    ],
    fix: r#"
Fix the errors and warnings shown in the output. Some can be fixed with
`cargo clippy --fix`. Run `cargo clippy --workspace --all-targets -- -D warnings` to see
the full output. If Clippy is missing, install it with `rustup component add clippy`."#,
    limits: r#"
The diagnostic has no file location, so `[[exceptions]]` cannot name this rule. Weakening
outside `foundry.toml` is not detected: `#[allow(...)]` attributes, edits to `clippy.toml`
or `[lints]`, `--cap-lints=allow` in `rustflags` or `RUSTFLAGS`, a `.cargo/config.toml`
alias that replaces the command, or removing `cargo foundry check` from CI."#,
    example: r#"
[rules]
"tool.clippy" = "deny""#,
};

pub(super) static FMT_DOC: RuleDoc = RuleDoc {
    summary: "Code must be formatted with rustfmt.",
    purpose: r#"
Runs `cargo fmt --all -- --check` and fails when it exits with a non-zero code: when some
code is not formatted, or rustfmt cannot parse a file. With `--check`, no file is changed.
Before that, Foundry runs `cargo fmt --version`. If rustfmt is not installed, the result
is `error` with an install hint, and the main command is not run."#,
    sections: &[DocSection {
        title: "How it runs",
        body: HOW_IT_RUNS,
    }],
    fix: r#"
Run `cargo fmt --all` to format the code, then run `cargo foundry check` again. If
rustfmt is missing, install it with `rustup component add rustfmt`."#,
    limits: r#"
The diagnostic has no file location, so `[[exceptions]]` cannot name this rule. Weakening
outside `foundry.toml` is not detected: `#[rustfmt::skip]` attributes, edits to
`rustfmt.toml`, a `.cargo/config.toml` alias that replaces the command, or removing
`cargo foundry check` from CI."#,
    example: r#"
[rules]
"tool.fmt" = "deny""#,
};

pub(super) static TEST_DOC: RuleDoc = RuleDoc {
    summary: "The workspace's tests must pass.",
    purpose: r#"
Runs `cargo test --workspace` and fails when it exits with a non-zero code: when a test
fails, a test binary crashes, or the code does not compile."#,
    sections: &[
        DocSection {
            title: "How it runs",
            body: HOW_IT_RUNS,
        },
        DocSection {
            title: "Safety",
            body: r#"
This rule compiles and runs project code, including build scripts, procedural macros and
tests. Do not use it on untrusted code outside a sandbox."#,
        },
    ],
    fix: r#"
Fix the failing tests or build errors shown in the output. Run `cargo test --workspace` to
see the full output."#,
    limits: r#"
The diagnostic has no file location, so `[[exceptions]]` cannot name this rule. A test
that never ends blocks the check until the CI timeout. Weakening outside `foundry.toml` is
not detected: `#[ignore]`d, deleted or weakened tests, a `.cargo/config.toml` alias that
replaces the command, or removing `cargo foundry check` from CI."#,
    example: r#"
[rules]
"tool.test" = "deny""#,
};
