use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;

use clap::{Args, CommandFactory as _, Parser, Subcommand, ValueEnum};

use crate::EXIT_USAGE;

/// Top-level command, as invoked by Cargo. The help text is set explicitly.
#[derive(Debug, Parser)]
#[command(
    name = "cargo",
    bin_name = "cargo",
    about = "AI-Rust-Foundry; run it as `cargo foundry`.",
    long_about = None,
    disable_help_subcommand = true
)]
pub enum Cargo {
    /// Check a Rust workspace against its `foundry.toml` policy.
    #[command(disable_help_subcommand = true)]
    Foundry(Foundry),
}

/// The `cargo foundry` command.
#[derive(Debug, Args)]
pub struct Foundry {
    /// The subcommand to run.
    #[command(subcommand)]
    pub command: Command,
}

/// Subcommands of `cargo foundry` (DES-0001 R-001, DES-0002 R-001).
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run every enabled rule and report the results.
    Check(CheckArgs),
    /// Explain a rule: purpose, default level, parameters, fixes and an example.
    Explain(ExplainArgs),
    /// Report every change that makes `foundry.toml` weaker than on the base branch.
    PolicyDiff(PolicyDiffArgs),
}

/// Arguments of `cargo foundry check`.
#[derive(Debug, Args)]
pub struct CheckArgs {
    /// Output format of the report.
    #[arg(long, value_enum, default_value_t = Format::Human)]
    pub format: Format,
    /// Path to a `Cargo.toml` inside the workspace to check.
    #[arg(long, value_name = "PATH")]
    pub manifest_path: Option<PathBuf>,
}

/// Arguments of `cargo foundry explain`.
#[derive(Debug, Args)]
pub struct ExplainArgs {
    /// ID of the rule to explain, for example `example.no-todo`.
    #[arg(value_name = "RULE-ID")]
    pub rule_id: String,
    /// Output format of the explanation.
    #[arg(long, value_enum, default_value_t = Format::Human)]
    pub format: Format,
}

/// Arguments of `cargo foundry policy-diff` (DES-0002 R-001).
#[derive(Debug, Args)]
pub struct PolicyDiffArgs {
    /// The base branch or commit, for example `origin/main`. The comparison uses the
    /// merge base of REV and `HEAD`.
    #[arg(long, value_name = "REV")]
    pub base: String,
    /// Output format of the report.
    #[arg(long, value_enum, default_value_t = Format::Human)]
    pub format: Format,
    /// Path to a `Cargo.toml` inside the workspace to compare.
    #[arg(long, value_name = "PATH")]
    pub manifest_path: Option<PathBuf>,
}

/// Output format of the `cargo foundry` subcommands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Format {
    /// Text meant for people.
    Human,
    /// One JSON document, the stable machine interface.
    Json,
}

/// The usage line of the most specific command named in `args`,
/// for example `Usage: cargo foundry check [OPTIONS]`.
pub fn usage(args: &[OsString]) -> String {
    let mut command = Cargo::command();
    command.build();
    for name in args.iter().skip(1).filter_map(|arg| arg.to_str()) {
        match command.find_subcommand(name) {
            Some(sub) => command = sub.clone(),
            None => break,
        }
    }
    command.render_usage().to_string()
}

/// Prints a clap error to stderr, ending it with a usage line, or help to stdout.
/// The exit code is 2 for invalid arguments and 0 for help.
pub fn write_clap_error(
    error: &clap::Error,
    args: &[OsString],
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> io::Result<u8> {
    let mut text = error.render().to_string();
    if !error.use_stderr() {
        stdout.write_all(text.as_bytes())?;
        return Ok(0);
    }
    if !text.contains("Usage:") {
        text.push('\n');
        text.push_str(&usage(args));
        text.push('\n');
    }
    let _ = stderr.write_all(text.as_bytes());
    Ok(EXIT_USAGE)
}

#[cfg(test)]
mod tests;
