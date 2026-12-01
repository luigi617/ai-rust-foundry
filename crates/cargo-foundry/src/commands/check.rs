use std::io::{self, Write};

use foundry_core::config::{Config, ConfigError};
use foundry_core::reporter::{human, json};
use foundry_core::{CheckOptions, Registry, Workspace};

use crate::cli::{CheckArgs, Format};
use crate::{EXIT_USAGE, Env, exit_code, workspace};

/// Runs the check and prints one report (or the config errors) in the chosen format.
/// Returns exit code 0, 1 or 2; cargo's reason for a missing workspace goes to `stderr`.
pub fn run(
    args: &CheckArgs,
    registry: &Registry,
    options: &CheckOptions,
    env: &Env,
    mut stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> io::Result<u8> {
    let color = env.color();
    let code = match load(args, registry, env, stderr) {
        Ok((config, workspace)) => {
            let report = foundry_core::check(&config, &workspace, options);
            match args.format {
                Format::Human => human::write_report(&report, color, &mut stdout)?,
                Format::Json => json::write_report(&report, &mut stdout)?,
            }
            exit_code(report.status())
        }
        Err(errors) => {
            match args.format {
                Format::Human => human::write_config_errors(&errors, color, &mut stdout)?,
                Format::Json => json::write_config_errors(&errors, &mut stdout)?,
            }
            EXIT_USAGE
        }
    };
    stdout.flush()?;
    Ok(code)
}

/// Finds the workspace root and loads only `<root>/foundry.toml` (DES-0001 R-003).
/// Writes why no workspace was found to `stderr`.
fn load<'r>(
    args: &CheckArgs,
    registry: &'r Registry,
    env: &Env,
    stderr: &mut dyn Write,
) -> Result<(Config<'r>, Workspace), Vec<ConfigError>> {
    let cargo = workspace::cargo_program(env.cargo.as_deref());
    let manifest_path = args.manifest_path.as_deref();
    let located = match (&env.current_dir, manifest_path) {
        (None, None) => Err("cannot read the current directory".to_owned()),
        (current_dir, _) => workspace::locate_root(&cargo, current_dir.as_deref(), manifest_path),
    };
    let root = located.map_err(|reason| {
        let _ = writeln!(stderr, "error: {reason}");
        vec![no_workspace()]
    })?;
    Config::load(&root, registry).map(|config| (config, Workspace { root, cargo }))
}

/// The error for a run with no workspace root (DES-0001 R-004). It has no file,
/// position or key, and is the same in every directory (DES-0001 R-025).
fn no_workspace() -> ConfigError {
    ConfigError {
        file: None,
        line: None,
        column: None,
        key: None,
        message: "no Cargo workspace found".to_owned(),
        help: Some(
            "run `cargo foundry check` inside a Cargo workspace, or pass `--manifest-path`"
                .to_owned(),
        ),
    }
}
