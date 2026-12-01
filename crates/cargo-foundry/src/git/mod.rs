use std::io::Write;
use std::path::Path;
use std::process::{Command, Output};

use foundry_core::config::ConfigError;

/// The help for a base that git cannot compare with (DES-0002 section 3.2).
const FETCH_HELP: &str = "fetch the base branch; in CI use `fetch-depth: 0`";

/// Reads `foundry.toml` in `root` at the merge base of `rev` and `HEAD` (DES-0002 R-002).
/// Runs only `git merge-base` and `git show`, so it never fetches, or changes refs,
/// the index or files (DES-0002 R-012). Git's own reason for an error goes to
/// `stderr`; the error itself names no path, so it is the same everywhere.
/// Returns `None` when the base has no `foundry.toml`.
pub fn base_file(
    root: &Path,
    rev: &str,
    stderr: &mut dyn Write,
) -> Result<Option<Vec<u8>>, ConfigError> {
    // A revision that starts with `-` would be read as an option.
    if rev.is_empty() || rev.starts_with('-') {
        return Err(error(format!("git cannot find the revision `{rev}`")));
    }
    let output = git(root, &["merge-base", rev, "HEAD"])?;
    let merge_base = match output.status.code() {
        Some(0) => String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        // Exit 1 means the two commits share no history, or a shallow clone does not
        // have it.
        Some(1) => {
            return Err(error(format!("`{rev}` and `HEAD` have no merge base")));
        }
        _ => {
            let reason = String::from_utf8_lossy(&output.stderr);
            let reason = reason.trim();
            let _ = writeln!(stderr, "error: git merge-base: {reason}");
            let message = if reason.contains("not a git repository") {
                "no git repository found".to_owned()
            } else {
                format!("git cannot find `{rev}` or `HEAD`")
            };
            return Err(error(message));
        }
    };

    // `./` makes the path relative to the workspace root, which may be a folder inside
    // the repository. A folder or symbolic link at the base prints text that is not a
    // valid config, so it counts as unreadable (DES-0002 R-010).
    let spec = format!("{merge_base}:./foundry.toml");
    let file = git(root, &["show", "--no-color", &spec])?;
    if file.status.success() {
        return Ok(Some(file.stdout));
    }
    let reason = String::from_utf8_lossy(&file.stderr);
    if reason.contains("does not exist in") || reason.contains("exists on disk, but not in") {
        return Ok(None);
    }
    let _ = writeln!(stderr, "error: git show: {}", reason.trim());
    // A partial clone does not have every object, and git must not fetch it (DES-0002
    // R-012). Comparing with the default config instead could hide a weaker change.
    let message = if is_missing_object(&file) {
        "the base `foundry.toml` is not in the local repository"
    } else {
        "git cannot read the base `foundry.toml`"
    };
    Err(error(message.to_owned()))
}

/// Whether `git show` failed because an object is not in the local repository, as in
/// a partial clone. With lazy fetch off, git says `bad object`; when the fetch is
/// refused, git says it could not fetch from the promisor remote.
fn is_missing_object(output: &Output) -> bool {
    let reason = String::from_utf8_lossy(&output.stderr);
    reason.contains("bad object") || reason.contains("from promisor remote")
}

/// Runs `git <args>` in `dir` with English messages and no optional locks. Git finds
/// the repository from `dir`, as cargo finds the workspace, even when the caller set
/// `GIT_DIR` or `GIT_WORK_TREE`, for example in a git hook; otherwise `./` could name
/// another folder. Git never fetches a missing object (DES-0002 R-012): git 2.44 and
/// later read `GIT_NO_LAZY_FETCH`, and an empty `GIT_ALLOW_PROTOCOL` makes older git
/// refuse every transport, so a lazy fetch fails without using the network.
fn git(dir: &Path, args: &[&str]) -> Result<Output, ConfigError> {
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("LC_ALL", "C")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_PREFIX")
        .output()
        .map_err(|err| error(format!("could not run `git`: {err}")))
}

/// A git error: no file, position or key (DES-0002 section 3.2, "Output").
fn error(message: String) -> ConfigError {
    ConfigError {
        file: None,
        line: None,
        column: None,
        key: None,
        message,
        help: Some(FETCH_HELP.to_owned()),
    }
}
