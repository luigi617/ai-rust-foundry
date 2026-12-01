use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The program to run for every Cargo command: `cargo_var` (the value of `$CARGO`) when
/// it is set and non-empty, otherwise `cargo` from `PATH` (DES-0001 R-002).
pub fn cargo_program(cargo_var: Option<&OsStr>) -> OsString {
    cargo_var
        .filter(|program| !program.is_empty())
        .unwrap_or(OsStr::new("cargo"))
        .to_owned()
}

/// Finds the workspace root with `<cargo> locate-project --workspace` run in `current_dir`.
/// Errors when cargo cannot start or the directory is not in a Cargo project.
pub fn locate_root(
    cargo: &OsStr,
    current_dir: Option<&Path>,
    manifest_path: Option<&Path>,
) -> Result<PathBuf, String> {
    let mut command = Command::new(cargo);
    if let Some(dir) = current_dir {
        command.current_dir(dir);
    }
    command.args(["locate-project", "--workspace", "--message-format", "plain"]);
    if let Some(path) = manifest_path {
        command.arg("--manifest-path").arg(path);
    }
    let program = cargo.to_string_lossy();
    let output = command
        .output()
        .map_err(|err| format!("could not run `{program}`: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let message = stderr.trim();
        let message = message.strip_prefix("error: ").unwrap_or(message);
        return Err(if message.is_empty() {
            format!("`{program} locate-project` failed ({})", output.status)
        } else {
            message.to_owned()
        });
    }
    let stdout = String::from_utf8(output.stdout)
        .map_err(|_| format!("`{program} locate-project` printed a path that is not UTF-8"))?;
    let manifest = Path::new(stdout.trim_end_matches(['\n', '\r']));
    manifest
        .parent()
        .filter(|root| !root.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .ok_or_else(|| format!("`{program} locate-project` printed no manifest path"))
}

#[cfg(test)]
mod tests;
