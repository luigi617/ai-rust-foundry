mod cli;
mod commands;
mod env;
mod git;
mod workspace;

use std::ffi::OsString;
use std::io::Write;

use clap::Parser as _;
use foundry_core::{CheckOptions, OverallStatus, Registry};

pub use env::Env;

use cli::{Cargo, Command};
use commands::{check, explain, policy_diff};

/// Exit code for usage errors and for runs that stop before any rule runs (DES-0001
/// section 3.2.2, "Overall result and exit code").
pub const EXIT_USAGE: u8 = 2;

/// The exit code of a check whose config was valid: 1 when it failed, otherwise 0.
fn exit_code(status: OverallStatus) -> u8 {
    match status {
        OverallStatus::Failed => 1,
        OverallStatus::Passed | OverallStatus::Incomplete => 0,
    }
}

/// Runs `cargo foundry` with the process arguments and returns the exit code.
/// `options` can skip rules, which then get status `not-run`.
pub fn run<I, T>(
    args: I,
    registry: &Registry,
    options: &CheckOptions,
    env: &Env,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
    let result = match Cargo::try_parse_from(&args) {
        Ok(Cargo::Foundry(foundry)) => match foundry.command {
            Command::Check(args) => check::run(&args, registry, options, env, stdout, stderr),
            Command::Explain(args) => explain::run(&args, registry, stdout, stderr),
            Command::PolicyDiff(args) => policy_diff::run(&args, registry, env, stdout, stderr),
        },
        Err(error) => cli::write_clap_error(&error, &args, stdout, stderr),
    };
    result.unwrap_or_else(|error| {
        let _ = writeln!(stderr, "error: could not write the output: {error}");
        EXIT_USAGE
    })
}
