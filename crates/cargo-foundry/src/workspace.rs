//! Which `cargo` to run and where the workspace root is (DES-0001 section 3.2.1).

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The program to run for every Cargo command: `$CARGO` when it is set and non-empty,
/// otherwise `cargo` from `PATH` (DES-0001 R-006).
pub fn cargo_program() -> OsString {
    program_from(std::env::var_os("CARGO"))
}

fn program_from(cargo_var: Option<OsString>) -> OsString {
    cargo_var
        .filter(|program| !program.is_empty())
        .unwrap_or_else(|| OsString::from("cargo"))
}

/// Finds the workspace root with
/// `<cargo> locate-project --workspace --message-format plain [--manifest-path PATH]`:
/// the directory that holds the printed `Cargo.toml` (DES-0001 R-003).
///
/// # Errors
///
/// Returns why the root could not be found, for example because `cargo` could not be
/// started or the directory is not inside a Cargo project (DES-0001 R-005).
pub fn locate_root(cargo: &OsStr, manifest_path: Option<&Path>) -> Result<PathBuf, String> {
    let mut command = Command::new(cargo);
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
mod tests {
    use super::*;

    #[test]
    fn empty_or_unset_cargo_falls_back_to_cargo_on_path() {
        assert_eq!(program_from(None), "cargo");
        assert_eq!(program_from(Some(OsString::new())), "cargo");
        assert_eq!(
            program_from(Some(OsString::from("/opt/cargo"))),
            "/opt/cargo"
        );
    }

    #[test]
    fn a_program_that_cannot_start_is_an_error() {
        let err = locate_root(OsStr::new("/no/such/cargo-program"), None)
            .expect_err("program does not exist");
        assert!(
            err.starts_with("could not run `/no/such/cargo-program`: "),
            "{err}"
        );
    }
}
