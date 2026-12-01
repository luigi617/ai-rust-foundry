use std::io::Write;
use std::path::Path;
use std::process::{Command, Output};

use foundry_core::BaseFile;
use foundry_core::config::ConfigError;

/// The help for a base that git cannot compare with (DES-0002 section 3.2).
const FETCH_HELP: &str = "fetch the base branch; in CI use `fetch-depth: 0`";

/// Reads `foundry.toml` in `root` at the merge base of `rev` and `HEAD` (DES-0002 R-002).
/// Runs only `git merge-base` and `git show`, so it never fetches, or changes refs,
/// the index or files (DES-0002 R-012). Git's own reason for an error goes to
/// `stderr`; the error itself names no path, so it is the same everywhere.
pub fn base_file(root: &Path, rev: &str, stderr: &mut dyn Write) -> Result<BaseFile, ConfigError> {
    // A revision that starts with `-` would be read as an option.
    if rev.is_empty() || rev.starts_with('-') {
        return Err(error(
            format!("git cannot find the revision `{rev}`"),
            FETCH_HELP,
        ));
    }
    let output = git(root, &["merge-base", rev, "HEAD"])?;
    let merge_base = match output.status.code() {
        Some(0) => String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        // Exit 1 means the two commits share no history, or a shallow clone does not
        // have it.
        Some(1) => {
            return Err(error(
                format!("`{rev}` and `HEAD` have no merge base"),
                FETCH_HELP,
            ));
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
            return Err(error(message, FETCH_HELP));
        }
    };
    if merge_base.is_empty() {
        return Err(error(
            format!("`{rev}` and `HEAD` have no merge base"),
            FETCH_HELP,
        ));
    }

    // `./` makes the path relative to the workspace root, which may be a folder inside
    // the repository.
    let spec = format!("{merge_base}:./foundry.toml");
    let file = git(root, &["show", "--no-color", &spec])?;
    if file.status.success() {
        // For a folder, `git show` lists it instead of failing. TOML cannot start with
        // this line, so a file is never taken for a folder.
        let folder = format!("tree {spec}\n\n");
        if file.stdout.starts_with(folder.as_bytes()) {
            return Ok(BaseFile::Unreadable("it is a folder".to_owned()));
        }
        // For a symbolic link, `git show` prints the path it points to. Read that file,
        // as the current side does on disk, so both sides are the same file (DES-0002
        // R-002).
        if let Some(target) = link_target(&file.stdout) {
            let linked = format!("{merge_base}:./{target}");
            let linked = git(root, &["show", "--no-color", &linked])?;
            if linked.status.success() && !linked.stdout.starts_with(b"tree ") {
                return Ok(BaseFile::Contents(linked.stdout));
            }
        }
        return Ok(BaseFile::Contents(file.stdout));
    }
    // Tell a missing file from one git cannot show, such as a submodule.
    let tree = git(root, &["show", "--no-color", &format!("{merge_base}:./")])?;
    if is_missing_object(&file) || is_missing_object(&tree) {
        // A partial clone does not have every object, and git must not fetch it
        // (DES-0002 R-012). Comparing with the default config instead could hide a
        // weaker change, so the comparison does not run.
        return Err(error(
            "the base `foundry.toml` is not in the local repository".to_owned(),
            FETCH_HELP,
        ));
    }
    let listed = tree.status.success()
        && String::from_utf8_lossy(&tree.stdout)
            .lines()
            .any(|name| name == "foundry.toml");
    Ok(if listed {
        BaseFile::Unreadable("git cannot show it".to_owned())
    } else {
        BaseFile::Missing
    })
}

/// The path in `contents` when it may be a symbolic link: one relative path on one
/// line. Such text is never a valid `foundry.toml`, which needs `=` or `[`, so a real
/// config is never taken for a link.
fn link_target(contents: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(contents).ok()?;
    let plain = !text.is_empty()
        && text.trim() == text
        && !text.starts_with(['/', '#'])
        && !text.contains(['\n', '\r', '=', '[']);
    plain.then_some(text)
}

/// Whether `git show` failed because an object is not in the local repository, as in
/// a partial clone. With lazy fetch off, git says `bad object`; when the fetch is
/// refused, git says it could not fetch from the promisor remote.
fn is_missing_object(output: &Output) -> bool {
    let reason = String::from_utf8_lossy(&output.stderr);
    !output.status.success()
        && (reason.contains("bad object") || reason.contains("from promisor remote"))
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
        .map_err(|err| error(format!("could not run `git`: {err}"), FETCH_HELP))
}

/// A git error: no file, position or key (DES-0002 section 3.2, "Output").
fn error(message: String, help: &str) -> ConfigError {
    ConfigError {
        file: None,
        line: None,
        column: None,
        key: None,
        message,
        help: Some(help.to_owned()),
    }
}
