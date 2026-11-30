//! `cargo foundry check` (DES-0001 section 3.2.1).
//!
//! Finds the workspace root, loads `<root>/foundry.toml`, runs the enabled rules and
//! prints one report to stdout. A run that cannot check anything (no workspace root,
//! a missing or invalid config) prints the config errors instead and exits 2, without
//! running any rule (DES-0001 R-026, R-027).

use std::io::{self, IsTerminal as _, Write};
use std::process::ExitCode;

use foundry_core::config::{Config, ConfigError};
use foundry_core::reporter::{self, human, json};
use foundry_core::{CheckContext, CheckOptions, Report};

use crate::EXIT_USAGE;
use crate::cli::{CheckArgs, Format};
use crate::workspace;

/// What a run prints: a check report, or the errors that stopped it.
enum Outcome {
    Report(Report),
    ConfigErrors(Vec<ConfigError>),
}

/// Runs the check and prints the report in the chosen format. Exits 0 or 1 with a
/// report, and 2 on a config error.
pub fn run(args: &CheckArgs) -> ExitCode {
    let outcome = match load(args) {
        Ok((config, ctx)) => {
            // DES-0003 R-028, R-029: progress lines only in human format.
            let ctx = match args.format {
                Format::Human => ctx.with_progress(print_progress),
                Format::Json => ctx,
            };
            Outcome::Report(foundry_core::check(&config, &ctx, &CheckOptions::default()))
        }
        Err(errors) => Outcome::ConfigErrors(errors),
    };
    let code = match &outcome {
        Outcome::Report(report) => report.exit_code(),
        Outcome::ConfigErrors(_) => EXIT_USAGE,
    };
    match print(&outcome, args.format) {
        Ok(()) => ExitCode::from(code),
        Err(err) => {
            eprintln!("error: could not write the report: {err}");
            ExitCode::from(EXIT_USAGE)
        }
    }
}

/// Writes one progress line to stderr. A line that cannot be written is dropped: the
/// report on stdout is what matters.
fn print_progress(line: &str) {
    let _ = writeln!(io::stderr(), "{line}");
}

/// Finds the workspace root and loads its config. Nothing else is read: a
/// `foundry.toml` anywhere but the root is ignored (DES-0001 R-004).
fn load(args: &CheckArgs) -> Result<(Config, CheckContext), Vec<ConfigError>> {
    let cargo = workspace::cargo_program();
    let root = workspace::locate_root(&cargo, args.manifest_path.as_deref())
        .map_err(|reason| vec![no_workspace(reason)])?;
    let config = Config::load(&root)?;
    let mut ctx = CheckContext::new(root, cargo)
        .with_boundaries(config.boundaries().to_vec())
        .with_policy(config.clone());
    if let Some(path) = &args.manifest_path {
        // Rules run Cargo in the workspace root, so a relative path must not depend on
        // the directory Foundry was started in.
        ctx = ctx.with_manifest_path(std::path::absolute(path).unwrap_or_else(|_| path.clone()));
    }
    Ok((config, ctx))
}

/// The config error for a run with no workspace root. It has no file, position or key.
fn no_workspace(reason: String) -> ConfigError {
    ConfigError {
        file: None,
        line: None,
        column: None,
        key: None,
        message: format!("no Cargo workspace found: {reason}"),
        help: Some(
            "run `cargo foundry check` inside a Cargo workspace, or pass `--manifest-path`"
                .to_owned(),
        ),
    }
}

/// Writes the outcome to stdout. In JSON mode this is exactly one document (DES-0001
/// R-051).
fn print(outcome: &Outcome, format: Format) -> io::Result<()> {
    let stdout = io::stdout();
    let color = format == Format::Human
        && reporter::color_enabled(
            stdout.is_terminal(),
            std::env::var_os("NO_COLOR").as_deref(),
        );
    let mut out = stdout.lock();
    match (outcome, format) {
        (Outcome::Report(report), Format::Human) => human::write_report(report, color, &mut out),
        (Outcome::Report(report), Format::Json) => json::write_report(report, &mut out),
        (Outcome::ConfigErrors(errors), Format::Human) => {
            human::write_config_errors(errors, color, &mut out)
        }
        (Outcome::ConfigErrors(errors), Format::Json) => {
            json::write_config_errors(errors, &mut out)
        }
    }?;
    out.flush()
}
