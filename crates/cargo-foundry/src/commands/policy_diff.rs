use std::io::{self, Write};

use foundry_core::config::Config;
use foundry_core::reporter::{human, json};
use foundry_core::{DiffStatus, PolicyDiff, Registry};

use crate::cli::{Format, PolicyDiffArgs};
use crate::commands::find_root;
use crate::{EXIT_USAGE, Env, git};

/// Compares `<root>/foundry.toml` with its version at the merge base of `--base` and
/// `HEAD`, and prints one report in the chosen format (DES-0002). Returns exit code 1
/// when something is weaker, 0 when nothing is, and 2 when the comparison did not run.
pub fn run(
    args: &PolicyDiffArgs,
    registry: &Registry,
    env: &Env,
    mut stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> io::Result<u8> {
    let diff = compare(args, registry, env, stderr);
    match args.format {
        Format::Human => human::write_policy_diff(&diff, env.color(), &mut stdout)?,
        Format::Json => json::write_policy_diff(&diff, &mut stdout)?,
    }
    stdout.flush()?;
    Ok(exit_code(diff.status()))
}

/// DES-0002 R-008, R-009.
fn exit_code(status: DiffStatus) -> u8 {
    match status {
        DiffStatus::Passed => 0,
        DiffStatus::Weaker => 1,
        DiffStatus::Error => EXIT_USAGE,
    }
}

/// Finds the root, loads the current config as `check` does, then reads the base file
/// with git. The first step that fails gives the errors (DES-0002 R-009).
fn compare(
    args: &PolicyDiffArgs,
    registry: &Registry,
    env: &Env,
    stderr: &mut dyn Write,
) -> PolicyDiff {
    let root = match find_root(args.manifest_path.as_deref(), env, "policy-diff", stderr) {
        Ok((root, _)) => root,
        Err(error) => return PolicyDiff::error(vec![error]),
    };
    let current = match Config::load(&root, registry) {
        Ok(config) => config,
        Err(errors) => return PolicyDiff::error(errors),
    };
    match git::base_file(&root, &args.base, stderr) {
        Ok(base) => PolicyDiff::compare(&current, base.as_deref()),
        Err(error) => PolicyDiff::error(vec![error]),
    }
}
