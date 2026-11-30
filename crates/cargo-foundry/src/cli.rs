//! Command line definition (DES-0001 section 3.2.1).
//!
//! Cargo runs `cargo-foundry` as `cargo foundry ...` and passes `foundry` as the first
//! argument, so the top-level command is named `cargo` and holds a single `foundry`
//! subcommand. Any other first argument is a usage error (R-002).

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

/// Top-level command, as invoked by Cargo.
///
/// The user-facing help text is set explicitly so this comment stays internal.
#[derive(Debug, Parser)]
#[command(
    name = "cargo",
    bin_name = "cargo",
    about = "AI-Native Rust Foundry; run it as `cargo foundry`.",
    long_about = None
)]
pub enum Cargo {
    /// Check a Rust workspace against its `foundry.toml` policy.
    #[command(version)]
    Foundry(Foundry),
}

/// The `cargo foundry` command.
#[derive(Debug, Args)]
pub struct Foundry {
    /// The subcommand to run.
    #[command(subcommand)]
    pub command: Command,
}

/// Subcommands of `cargo foundry` (R-001).
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run every enabled rule and report the results.
    Check(CheckArgs),
    /// Explain a rule: purpose, default level, parameters, fixes and an example.
    Explain(ExplainArgs),
    /// Create a `foundry.toml` at the workspace root.
    Init(InitArgs),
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
    /// ID of the rule to explain, for example `tool.fmt`.
    #[arg(value_name = "RULE-ID")]
    pub rule_id: String,
}

/// Arguments of `cargo foundry init`.
#[derive(Debug, Args)]
pub struct InitArgs {
    /// Path to a `Cargo.toml` inside the workspace to initialize.
    #[arg(long, value_name = "PATH")]
    pub manifest_path: Option<PathBuf>,
}

/// Report format of `cargo foundry check`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Format {
    /// Text meant for people.
    Human,
    /// One JSON document, the stable machine interface.
    Json,
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::Cargo;

    #[test]
    fn command_definition_is_valid() {
        Cargo::command().debug_assert();
    }
}
