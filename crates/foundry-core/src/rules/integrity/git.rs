//! Reading `foundry.toml` at the base revision with local git only (DES-0004 section
//! 3.2, "Reading the base version").
//!
//! Every git command runs in the workspace root with `GIT_TERMINAL_PROMPT=0`,
//! `GIT_NO_LAZY_FETCH=1` and stdin closed (R-003). Only read-only subcommands are run:
//! `version`, `rev-parse`, `config --get`, `ls-tree` and `cat-file` (R-002, R-005).

use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::config::CONFIG_FILE;
use crate::rule::RuleError;

/// The variables set for every git command (R-003).
const ENV: [(&str, &str); 2] = [("GIT_TERMINAL_PROMPT", "0"), ("GIT_NO_LAZY_FETCH", "1")];

/// The first git version that honors `GIT_NO_LAZY_FETCH` (R-004).
const NO_LAZY_FETCH_SINCE: (u32, u32) = (2, 44);

/// The most lines of git's stderr kept in an error reason.
const STDERR_LINES: usize = 5;

const INSTALL_HELP: &str = "Install git and make sure it is on `PATH`.";
const WORK_TREE_HELP: &str =
    "Run `cargo foundry check` inside a git repository: the base policy is read with git.";
const PARTIAL_CLONE_HELP: &str = "Upgrade git to 2.44 or later, or use a full clone.";
const FETCH_HELP: &str =
    "Fetch the base ref, e.g. `git fetch origin main`, or use `fetch-depth: 0` in CI.";

/// `foundry.toml` at the base revision.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum BaseFile {
    /// `git ls-tree` listed nothing: the policy is being introduced (R-012).
    Absent,
    /// The file's content at `commit`.
    Present {
        /// The commit `base` resolved to.
        commit: String,
        /// The file's bytes.
        bytes: Vec<u8>,
    },
}

/// Reads `foundry.toml` at the revision `base`, for the workspace at `root`.
///
/// # Errors
///
/// Returns a [`RuleError`] for every case in which the file cannot be shown to be
/// absent or read in full (R-004, R-010, R-011, R-013).
pub(super) fn read_base(root: &Path, base: &str) -> Result<BaseFile, RuleError> {
    let git = Git { root };

    // Step 1.
    let version = git.run(&["version"])?;
    if !version.status.success() {
        return Err(git.failed("version", &version, Some(INSTALL_HELP)));
    }
    let version = parse_version(&String::from_utf8_lossy(&version.stdout));

    // Step 2.
    let inside = git.run(&["rev-parse", "--is-inside-work-tree"])?;
    if !inside.status.success() || inside.stdout.trim_ascii() != b"true" {
        return Err(RuleError {
            reason: with_stderr(
                "the workspace root is not in a git work tree".to_owned(),
                &inside,
            ),
            help: Some(WORK_TREE_HELP.to_owned()),
        });
    }

    // Step 3 (R-004), before any object is read.
    if git.is_partial_clone()? && version.is_none_or(|version| version < NO_LAZY_FETCH_SINCE) {
        let found = version.map_or("a git version that cannot be parsed".to_owned(), |v| {
            format!("git {}.{}", v.0, v.1)
        });
        return Err(RuleError {
            reason: format!(
                "the repository is a partial clone, and {found} could download missing \
                 objects: `GIT_NO_LAZY_FETCH` needs git 2.44 or later"
            ),
            help: Some(PARTIAL_CLONE_HELP.to_owned()),
        });
    }

    // Step 4 (R-011). `--end-of-options` keeps `base` from being read as an option.
    let spec = format!("{base}^{{commit}}");
    let resolved = git.run(&[
        "rev-parse",
        "--verify",
        "--quiet",
        "--end-of-options",
        &spec,
    ])?;
    let commit = String::from_utf8_lossy(&resolved.stdout).trim().to_owned();
    if !resolved.status.success() || commit.is_empty() {
        return Err(RuleError {
            reason: with_stderr(
                format!("`base` {base:?} does not resolve to a commit"),
                &resolved,
            ),
            help: Some(FETCH_HELP.to_owned()),
        });
    }

    // Step 5. The pathspec is relative to the workspace root, which may be a subfolder.
    let listed = git.run(&["ls-tree", "-z", &commit, "--", CONFIG_FILE])?;
    if !listed.status.success() {
        return Err(git.failed("ls-tree", &listed, None));
    }
    let oid = match parse_ls_tree(&listed.stdout) {
        Ok(None) => return Ok(BaseFile::Absent),
        Ok(Some(oid)) => oid,
        Err(problem) => {
            return Err(RuleError {
                reason: format!("`{CONFIG_FILE}` at {base:?} (commit {commit}) {problem}"),
                help: Some(format!(
                    "Make `{CONFIG_FILE}` a regular file on the base branch, or set `base` \
                     to a revision where it is one."
                )),
            });
        }
    };

    // Step 6. A missing object fails here and is never treated as absent (R-013).
    let blob = git.run(&["cat-file", "blob", &oid])?;
    if !blob.status.success() {
        return Err(git.failed("cat-file", &blob, None));
    }
    Ok(BaseFile::Present {
        commit,
        bytes: blob.stdout,
    })
}

/// Runs git in the workspace root.
struct Git<'a> {
    root: &'a Path,
}

impl Git<'_> {
    /// Runs `git <args>` to the end with the output captured.
    fn run(&self, args: &[&str]) -> Result<Output, RuleError> {
        Command::new("git")
            .args(args)
            .current_dir(self.root)
            .envs(ENV)
            .stdin(Stdio::null())
            .output()
            .map_err(|err| RuleError {
                reason: format!("could not run `git {}`: {err}", args[0]),
                help: Some(INSTALL_HELP.to_owned()),
            })
    }

    /// Whether the repository is a partial clone: `extensions.partialClone` is set, or a
    /// remote is a promisor. A `git config` failure other than "not found" is an error.
    fn is_partial_clone(&self) -> Result<bool, RuleError> {
        let extension = self.run(&["config", "--get", "extensions.partialClone"])?;
        if self.found(&extension)? {
            return Ok(true);
        }
        let promisors = self.run(&[
            "config",
            "--type=bool",
            "--get-regexp",
            r"^remote\..*\.promisor$",
        ])?;
        Ok(self.found(&promisors)?
            && String::from_utf8_lossy(&promisors.stdout)
                .lines()
                .any(|line| line.split_whitespace().last() == Some("true")))
    }

    /// Whether a `git config --get*` call found its key: exit 0 is found, exit 1 is not.
    fn found(&self, output: &Output) -> Result<bool, RuleError> {
        match output.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(self.failed("config", output, None)),
        }
    }

    /// The error for a git command that did not succeed.
    fn failed(&self, subcommand: &str, output: &Output, help: Option<&str>) -> RuleError {
        let status = match output.status.code() {
            Some(code) => format!("exit code {code}"),
            None => "a signal".to_owned(),
        };
        RuleError {
            reason: with_stderr(format!("`git {subcommand}` failed with {status}"), output),
            help: help.map(str::to_owned),
        }
    }
}

/// `reason`, followed by the last lines of git's stderr when there are any.
fn with_stderr(reason: String, output: &Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .collect();
    let tail = &lines[lines.len().saturating_sub(STDERR_LINES)..];
    if tail.is_empty() {
        reason
    } else {
        format!("{reason}:\n{}", tail.join("\n"))
    }
}

/// The major and minor version in `git version` output, for example `(2, 39)` for
/// `git version 2.39.3 (Apple Git-145)`.
fn parse_version(stdout: &str) -> Option<(u32, u32)> {
    let version = stdout.trim().strip_prefix("git version ")?;
    let mut parts = version.split(['.', ' ']);
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

/// The object ID of a regular file in `git ls-tree -z` output, `None` for empty output,
/// or why the listed entry cannot be read as the policy file.
fn parse_ls_tree(stdout: &[u8]) -> Result<Option<String>, String> {
    let text = String::from_utf8_lossy(stdout);
    let entries: Vec<&str> = text.split('\0').filter(|entry| !entry.is_empty()).collect();
    let entry = match entries[..] {
        [] => return Ok(None),
        [entry] => entry,
        _ => return Err(format!("has {} tree entries", entries.len())),
    };
    let (meta, _path) = entry
        .split_once('\t')
        .ok_or_else(|| format!("has an unreadable tree entry {entry:?}"))?;
    match meta.split(' ').collect::<Vec<_>>()[..] {
        ["100644" | "100755", "blob", oid] => Ok(Some(oid.to_owned())),
        [mode, ..] => {
            let kind = match mode {
                "040000" => "a directory",
                "120000" => "a symbolic link",
                "160000" => "a submodule",
                _ => "not a regular file",
            };
            Err(format!("is {kind} (mode {mode}), not a regular file"))
        }
        [] => Err(format!("has an unreadable tree entry {entry:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_git_versions() {
        assert_eq!(parse_version("git version 2.44.0\n"), Some((2, 44)));
        assert_eq!(
            parse_version("git version 2.39.3 (Apple Git-145)\n"),
            Some((2, 39))
        );
        assert_eq!(parse_version("git version 2.45.1.windows.1"), Some((2, 45)));
        assert_eq!(parse_version("git version 3"), None);
        assert_eq!(parse_version("hg 6.0"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn old_versions_sort_before_the_lazy_fetch_guard() {
        assert!((2, 39) < NO_LAZY_FETCH_SINCE);
        assert!((2, 44) >= NO_LAZY_FETCH_SINCE);
        assert!((3, 0) > NO_LAZY_FETCH_SINCE);
    }

    #[test]
    fn empty_ls_tree_output_is_absent() {
        assert_eq!(parse_ls_tree(b""), Ok(None));
    }

    #[test]
    fn regular_files_give_their_object_id() {
        let oid = "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391";
        for mode in ["100644", "100755"] {
            let line = format!("{mode} blob {oid}\tfoundry.toml\0");
            assert_eq!(parse_ls_tree(line.as_bytes()), Ok(Some(oid.to_owned())));
        }
    }

    #[test]
    fn other_entries_are_not_regular_files() {
        for (line, kind) in [
            ("040000 tree abc\tfoundry.toml\0", "a directory"),
            ("120000 blob abc\tfoundry.toml\0", "a symbolic link"),
            ("160000 commit abc\tfoundry.toml\0", "a submodule"),
        ] {
            let error = parse_ls_tree(line.as_bytes()).expect_err(line);
            assert!(error.contains(kind), "{error}");
        }
        assert!(parse_ls_tree(b"garbage\0").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn stderr_tail_keeps_the_last_lines() {
        use std::os::unix::process::ExitStatusExt as _;
        let output = Output {
            status: std::process::ExitStatus::from_raw(0),
            stdout: Vec::new(),
            stderr: b"1\n2\n\n3\n4\n5\n6\n".to_vec(),
        };
        assert_eq!(with_stderr("r".to_owned(), &output), "r:\n2\n3\n4\n5\n6");
        let quiet = Output {
            stderr: Vec::new(),
            ..output
        };
        assert_eq!(with_stderr("r".to_owned(), &quiet), "r");
    }
}
