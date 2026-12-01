use std::io::{self, Write};

use foundry_core::config::{Config, ConfigError};
use foundry_core::reporter::{human, json};
use foundry_core::{CheckOptions, Registry, Workspace};

use crate::cli::{CheckArgs, Format};
use crate::commands::find_root;
use crate::{EXIT_USAGE, Env, exit_code};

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
    let (root, cargo) = find_root(args.manifest_path.as_deref(), env, "check", stderr)
        .map_err(|error| vec![error])?;
    Config::load(&root, registry).map(|config| (config, Workspace { root, cargo }))
}
