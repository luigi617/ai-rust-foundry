use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};

use foundry_core::config::ConfigError;

use crate::{Env, workspace};

pub mod check;
pub mod explain;
pub mod policy_diff;

/// Finds the workspace root and the cargo program. Writes why no workspace was found
/// to `stderr`, and errors with the `no Cargo workspace found` error that names
/// `cargo foundry <command>`.
pub(crate) fn find_root(
    manifest_path: Option<&Path>,
    env: &Env,
    command: &str,
    stderr: &mut dyn Write,
) -> Result<(PathBuf, OsString), ConfigError> {
    let cargo = workspace::cargo_program(env.cargo.as_deref());
    let located = match (&env.current_dir, manifest_path) {
        (None, None) => Err("cannot read the current directory".to_owned()),
        (current_dir, _) => workspace::locate_root(&cargo, current_dir.as_deref(), manifest_path),
    };
    let root = located.map_err(|reason| {
        let _ = writeln!(stderr, "error: {reason}");
        no_workspace(command)
    })?;
    Ok((root, cargo))
}

/// The error for a run with no workspace root (DES-0001 R-004). It has no file,
/// position or key, and is the same in every directory (DES-0001 R-025).
fn no_workspace(command: &str) -> ConfigError {
    ConfigError {
        file: None,
        line: None,
        column: None,
        key: None,
        message: "no Cargo workspace found".to_owned(),
        help: Some(format!(
            "run `cargo foundry {command}` inside a Cargo workspace, or pass `--manifest-path`"
        )),
    }
}
