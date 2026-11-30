//! Fixtures for end-to-end tests that need a Cargo workspace (DES-0001 section 5).
//!
//! A [`Fixture`] is a temporary directory holding:
//!
//! - `ws/`: a Cargo workspace with member crates under `ws/crates/`;
//! - `bin/cargo`: the Cargo shim. It appends each invocation's arguments to `shim.log`,
//!   passes `locate-project` and `metadata` to the real `cargo` (`$REAL_CARGO`), and
//!   exits 0 with no output for every other command;
//! - `elsewhere/`: an empty directory outside the workspace.
//!
//! Each test binary compiles this module and uses only part of it.
#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use tempfile::TempDir;

const SHIM: &str = r#"#!/bin/sh
printf '%s\n' "$*" >> "$SHIM_LOG"
case "$1" in
  locate-project|metadata) exec "$REAL_CARGO" "$@" ;;
  *) exit 0 ;;
esac
"#;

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

    /// `cargo-foundry foundry <args>` run from the workspace root, with `$CARGO` set to
    /// the shim.
    pub fn foundry(&self, args: &[&str]) -> Command {
        let mut cmd = Command::cargo_bin("cargo-foundry").expect("binary is built");
        cmd.current_dir(self.root())
            .env("CARGO", self.shim())
            .env("REAL_CARGO", env!("CARGO"))
            .env("SHIM_LOG", self.path("shim.log"))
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
