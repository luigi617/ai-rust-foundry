//! `tool.fmt`, `tool.clippy` and `tool.test`: checks that run existing tools (DES-0003).
//!
//! Each rule runs one fixed cargo command in the workspace root. Exit code 0 passes,
//! any other exit code fails with one diagnostic, and anything else is an error.

mod doc;
mod process;
mod tail;

use crate::rule::{
    CheckContext, Finding, Level, ParamSpec, Rule, RuleDoc, RuleError, RuleId, RuleOutcome,
};
use process::{ProcessError, ProcessOutput, ProcessRunner, SystemRunner, ToolCommand};

/// The variables set for every tool command; everything else is inherited (R-006).
const ENV: &[(&str, &str)] = &[("CARGO_TERM_COLOR", "never")];

/// The help of a command that cannot be started.
const START_HELP: &str = "Check that `$CARGO`, or `cargo` on `PATH`, is a working cargo.";

/// A rule that runs one fixed cargo command.
pub(crate) struct ToolRule {
    id: RuleId,
    /// The cargo arguments of the command (R-001 to R-003).
    args: &'static [&'static str],
    /// The rustup component to probe for before the command runs (R-010).
    component: Option<&'static str>,
    /// The help of the diagnostic when the command fails (DES-0003 3.2.5).
    help: &'static str,
    doc: &'static RuleDoc,
}

/// `tool.clippy`: `cargo clippy --workspace --all-targets -- -D warnings`.
pub(crate) static CLIPPY: ToolRule = ToolRule {
    id: RuleId::new("tool.clippy"),
    args: &[
        "clippy",
        "--workspace",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ],
    component: Some("clippy"),
    help: "Fix the errors and warnings shown above. Some can be fixed with \
           `cargo clippy --fix`. Run `cargo clippy --workspace --all-targets -- -D warnings` \
           to see the full output.",
    doc: &doc::CLIPPY_DOC,
};

/// `tool.fmt`: `cargo fmt --all -- --check`.
pub(crate) static FMT: ToolRule = ToolRule {
    id: RuleId::new("tool.fmt"),
    args: &["fmt", "--all", "--", "--check"],
    component: Some("rustfmt"),
    help: "Run `cargo fmt --all` to format the code, then run `cargo foundry check` again.",
    doc: &doc::FMT_DOC,
};

/// `tool.test`: `cargo test --workspace`.
pub(crate) static TEST: ToolRule = ToolRule {
    id: RuleId::new("tool.test"),
    args: &["test", "--workspace"],
    component: None,
    help: "Fix the failing tests or build errors shown above. Run `cargo test --workspace` \
           to see the full output.",
    doc: &doc::TEST_DOC,
};

impl Rule for ToolRule {
    fn id(&self) -> RuleId {
        self.id
    }

    fn default_level(&self) -> Level {
        Level::Deny
    }

    // DES-0003 R-024: the commands are fixed, so there are no parameters.
    fn params(&self) -> &'static [ParamSpec] {
        &[]
    }

    // DES-0003 R-017: one diagnostic for the whole run, without a location.
    fn has_locations(&self) -> bool {
        false
    }

    // DES-0003 R-026.
    fn accepts_exceptions(&self) -> bool {
        false
    }

    fn disabled_notice(&self) -> Option<&'static str> {
        None
    }

    fn doc(&self) -> &'static RuleDoc {
        self.doc
    }

    fn run(&self, ctx: &CheckContext) -> Result<RuleOutcome, RuleError> {
        self.run_with(ctx, &SystemRunner)
    }
}

impl ToolRule {
    /// Probes for the tool, then runs the command and maps its result (DES-0003 3.2.4).
    fn run_with(
        &self,
        ctx: &CheckContext,
        runner: &dyn ProcessRunner,
    ) -> Result<RuleOutcome, RuleError> {
        if let Some(component) = self.component {
            probe(ctx, runner, self.args[0], component)?;
        }
        let command = display(self.args);
        ctx.progress(&format!("Running {}: {command}", self.id));
        let output = runner
            .run(&tool_command(ctx, self.args))
            .map_err(|err| RuleError {
                help: matches!(err, ProcessError::Start(_)).then(|| START_HELP.to_owned()),
                reason: reason(ctx, &command, &err),
            })?;
        match output.code {
            Some(0) => Ok(RuleOutcome::default()),
            Some(code) => Ok(RuleOutcome {
                findings: vec![Finding {
                    message: format!("`{command}` exited with code {code}"),
                    location: None,
                    help: Some(self.help.to_owned()),
                    output: tail::output(&output.stdout, &output.stderr),
                }],
                ..RuleOutcome::default()
            }),
            None => Err(RuleError {
                reason: format!("`{command}` was terminated by a signal"),
                help: Some(format!("Run `{command}` to see what happens.")),
            }),
        }
    }
}

/// Runs `cargo <subcommand> --version` and returns an error with an install hint unless
/// it exits with code 0 (R-010 to R-013).
fn probe(
    ctx: &CheckContext,
    runner: &dyn ProcessRunner,
    subcommand: &str,
    component: &str,
) -> Result<(), RuleError> {
    let args = [subcommand, "--version"];
    let command = display(&args);
    let install = format!("`rustup component add {component}`");
    match runner.run(&tool_command(ctx, &args)) {
        Ok(ProcessOutput { code: Some(0), .. }) => Ok(()),
        Ok(ProcessOutput { code, .. }) => Err(RuleError {
            reason: match code {
                Some(code) => format!("`{command}` exited with code {code}"),
                None => format!("`{command}` was terminated by a signal"),
            },
            help: Some(format!(
                "{component} is not installed for this toolchain. Install it with {install}."
            )),
        }),
        Err(err) => Err(RuleError {
            reason: reason(ctx, &command, &err),
            help: Some(format!(
                "{START_HELP} If it is, install {component} with {install}."
            )),
        }),
    }
}

/// The command with the given cargo arguments, run in the workspace root (R-004).
fn tool_command<'a>(ctx: &'a CheckContext, args: &'a [&'a str]) -> ToolCommand<'a> {
    ToolCommand {
        program: ctx.cargo(),
        args,
        dir: ctx.root(),
        env: ENV,
    }
}

/// The command as shown in messages, for example `cargo test --workspace`.
fn display(args: &[&str]) -> String {
    std::iter::once("cargo")
        .chain(args.iter().copied())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The `RuleError.reason` for a command that gave no exit status.
fn reason(ctx: &CheckContext, command: &str, err: &ProcessError) -> String {
    match err {
        ProcessError::Start(err) => {
            format!("could not start `{}`: {err}", ctx.cargo().to_string_lossy())
        }
        ProcessError::Read(err) => format!("could not read the output of `{command}`: {err}"),
        ProcessError::Wait(err) => format!("could not wait for `{command}` to end: {err}"),
    }
}

#[cfg(test)]
mod tests;
