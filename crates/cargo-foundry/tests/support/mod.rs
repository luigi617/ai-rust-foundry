//! Fixtures for end-to-end tests that need a Cargo workspace (DES-0001 section 5).
//!
//! A [`Fixture`] is a temporary directory holding:
//!
//! - `ws/`: a Cargo workspace with member crates under `ws/crates/`;
//! - `bin/cargo`: the Cargo shim. It appends each invocation's arguments to `shim.log`
//!   and passes `locate-project` and `metadata` to the real `cargo` (`$REAL_CARGO`).
//!   For `fmt`, `clippy` and `test` it also appends a [`ToolCall`] to `calls.log`, then
//!   runs `bin/behavior.sh` if it exists (see [`Fixture::behave`]). Every other command,
//!   and every tool command the behavior does not end, exits 0 with no output;
//! - `elsewhere/`: an empty directory outside the workspace.
//!
//! [`Fixture::commit_base`] makes the workspace a git repository whose committed
//! `foundry.toml` is also stored at `refs/remotes/origin/main`, so
//! `integrity.policy-weakening` with `base = "origin/main"` passes (DES-0001 section 5).
//!
//! Each test binary compiles this module and uses only part of it.
#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use tempfile::TempDir;

/// Variables that keep git independent of the user's git configuration.
const GIT_ISOLATION: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];

/// The identity used for test commits.
const GIT_IDENTITY: [(&str, &str); 4] = [
    ("GIT_AUTHOR_NAME", "Foundry Test"),
    ("GIT_AUTHOR_EMAIL", "test@example.com"),
    ("GIT_COMMITTER_NAME", "Foundry Test"),
    ("GIT_COMMITTER_EMAIL", "test@example.com"),
];

const SHIM: &str = r#"#!/bin/sh
printf '%s\n' "$*" >> "$SHIM_LOG"
case "$1" in
  locate-project|metadata) exec "$REAL_CARGO" "$@" ;;
  fmt|clippy|test) ;;
  *) exit 0 ;;
esac
stdin=$(cat)
printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$*" "$(pwd -P)" "${FOO-<unset>}" \
  "${RUSTFLAGS-<unset>}" "${CARGO_TERM_COLOR-<unset>}" "$stdin" >> "$SHIM_CALLS"
if [ -f "$SHIM_BEHAVIOR" ]; then . "$SHIM_BEHAVIOR"; fi
exit 0
"#;

/// One `fmt`, `clippy` or `test` call recorded by the shim. Unset variables are
/// recorded as `<unset>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    /// The arguments, joined with spaces.
    pub args: String,
    /// The physical working directory.
    pub cwd: PathBuf,
    /// `$FOO`.
    pub foo: String,
    /// `$RUSTFLAGS`.
    pub rustflags: String,
    /// `$CARGO_TERM_COLOR`.
    pub color: String,
    /// Everything read from stdin, without trailing newlines.
    pub stdin: String,
}

/// A temporary Cargo workspace with a Cargo shim.
pub struct Fixture {
    dir: TempDir,
}

impl Fixture {
    /// A workspace whose members are `crates/*`, with one member crate `a` and no
    /// `foundry.toml`.
    pub fn new() -> Self {
        let dir = tempfile::tempdir().expect("temporary directory");
        let fixture = Self { dir };
        fixture.write(
            "ws/Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n",
        );
        fixture.add_crate("a", &[]);
        fs::create_dir(fixture.path("elsewhere")).expect("create directory");
        fixture.write("bin/cargo", SHIM);
        let shim = fixture.shim();
        fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).expect("chmod shim");
        fixture
    }

    /// A workspace with `foundry.toml` set to `config`.
    pub fn with_config(config: &str) -> Self {
        let fixture = Self::new();
        fixture.write("ws/foundry.toml", config);
        fixture
    }

    /// Adds the member crate `crates/<name>` with path dependencies on `deps`.
    pub fn add_crate(&self, name: &str, deps: &[&str]) {
        let mut manifest =
            format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n");
        manifest.push_str("\n[dependencies]\n");
        for dep in deps {
            manifest.push_str(&format!("{dep} = {{ path = \"../{dep}\" }}\n"));
        }
        self.write(&format!("ws/crates/{name}/Cargo.toml"), &manifest);
        self.write(&format!("ws/crates/{name}/src/lib.rs"), "");
    }

    /// The absolute path of `relative` inside the fixture directory.
    pub fn path(&self, relative: &str) -> PathBuf {
        self.dir.path().join(relative)
    }

    /// The workspace root.
    pub fn root(&self) -> PathBuf {
        self.path("ws")
    }

    /// The Cargo shim.
    pub fn shim(&self) -> PathBuf {
        self.path("bin/cargo")
    }

    /// Writes `contents` to `relative`, creating parent directories.
    pub fn write(&self, relative: &str, contents: &str) {
        let path = self.path(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create directory");
        }
        fs::write(path, contents).expect("write fixture file");
    }

    /// Every shim invocation so far, one line of arguments each.
    pub fn shim_log(&self) -> Vec<String> {
        fs::read_to_string(self.path("shim.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// Runs the real git in the fixture directory `relative` and returns its stdout.
    /// Panics when git fails.
    pub fn git(&self, relative: &str, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(self.path(relative))
            .envs(GIT_ISOLATION)
            .envs(GIT_IDENTITY)
            .output()
            .expect("run git");
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).expect("UTF-8 git output")
    }

    /// Makes `relative` a git repository on branch `main`, commits everything in it, and
    /// stores the commit at `refs/remotes/origin/main` as well.
    pub fn commit_base_in(&self, relative: &str) {
        self.git(relative, &["init", "-q", "-b", "main"]);
        self.git(relative, &["add", "-A"]);
        self.git(relative, &["commit", "-q", "-m", "base"]);
        self.git(
            relative,
            &["update-ref", "refs/remotes/origin/main", "HEAD"],
        );
    }

    /// [`commit_base_in`](Self::commit_base_in) for the workspace.
    pub fn commit_base(&self) {
        self.commit_base_in("ws");
    }

    /// Sets shell code that the shim runs for each `fmt`, `clippy` and `test` call, with
    /// the arguments in `$*`. It can print output, `exit` with a code or kill itself.
    pub fn behave(&self, script: &str) {
        self.write("bin/behavior.sh", script);
    }

    /// The `fmt`, `clippy` and `test` calls so far, in order.
    pub fn tool_calls(&self) -> Vec<ToolCall> {
        fs::read_to_string(self.path("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(|line| {
                let fields: Vec<&str> = line.split('\t').collect();
                let [args, cwd, foo_var, rustflags, color, stdin] = fields[..] else {
                    panic!("bad call record {line:?}");
                };
                ToolCall {
                    args: args.to_owned(),
                    cwd: PathBuf::from(cwd),
                    foo: foo_var.to_owned(),
                    rustflags: rustflags.to_owned(),
                    color: color.to_owned(),
                    stdin: stdin.to_owned(),
                }
            })
            .collect()
    }

    /// The arguments of each `fmt`, `clippy` and `test` call so far.
    pub fn tool_args(&self) -> Vec<String> {
        self.tool_calls()
            .into_iter()
            .map(|call| call.args)
            .collect()
    }

    /// `cargo-foundry foundry <args>` run from the workspace root, with `$CARGO` set to
    /// the shim.
    pub fn foundry(&self, args: &[&str]) -> Command {
        let mut cmd = Command::cargo_bin("cargo-foundry").expect("binary is built");
        cmd.current_dir(self.root())
            .env("CARGO", self.shim())
            .env("REAL_CARGO", env!("CARGO"))
            .env("SHIM_LOG", self.path("shim.log"))
            .env("SHIM_CALLS", self.path("calls.log"))
            .env("SHIM_BEHAVIOR", self.path("bin/behavior.sh"))
            .envs(GIT_ISOLATION)
            .env_remove("NO_COLOR")
            .arg("foundry")
            .args(args);
        cmd
    }
}

/// Parses stdout as exactly one JSON document and nothing else (DES-0001 R-051).
pub fn json_document(stdout: &[u8]) -> serde_json::Value {
    let text = std::str::from_utf8(stdout).expect("UTF-8 output");
    let mut values = serde_json::Deserializer::from_str(text).into_iter::<serde_json::Value>();
    let value = values
        .next()
        .expect("one JSON document")
        .expect("valid JSON");
    assert!(values.next().is_none(), "more than one document:\n{text}");
    value
}

/// Whether `path` is an empty directory.
pub fn is_empty_dir(path: &Path) -> bool {
    fs::read_dir(path).expect("read directory").next().is_none()
}
