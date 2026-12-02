use std::env::consts::EXE_SUFFIX;
use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use cargo_foundry::Env;
use foundry_core::{CheckOptions, Registry, RuleId};
use serde_json::Value;
use tempfile::TempDir;

/// A temporary Cargo workspace with a fake `cargo`.
pub struct Fixture {
    dir: TempDir,
}

impl Fixture {
    /// A workspace without `foundry.toml`.
    pub fn new() -> Self {
        let fixture = Self {
            dir: tempfile::tempdir().expect("temporary directory"),
        };
        fixture.write(
            "ws/Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n",
        );
        fixture.write(
            "ws/crates/app/Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        fixture.write("ws/crates/app/src/main.rs", "fn main() {}\n");
        fs::create_dir(fixture.path("elsewhere")).expect("create directory");
        install_fake(
            &fixture.cargo(),
            &fixture.path("cargo.log"),
            env!("CARGO").as_ref(),
            "locate-project",
        );
        fixture
    }

    /// A workspace whose `foundry.toml` is `config`.
    pub fn with_config(config: &str) -> Self {
        let fixture = Self::new();
        fixture.write("ws/foundry.toml", config);
        fixture
    }

    /// The absolute path of `relative` inside the fixture directory.
    pub fn path(&self, relative: &str) -> PathBuf {
        self.dir.path().join(relative)
    }

    /// The workspace root.
    pub fn root(&self) -> PathBuf {
        self.path("ws")
    }

    /// The fake `cargo`.
    pub fn cargo(&self) -> PathBuf {
        self.path(&format!("bin/cargo{EXE_SUFFIX}"))
    }

    /// Writes `contents` to `relative`, creating parent directories.
    pub fn write(&self, relative: &str, contents: &str) {
        let path = self.path(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create directory");
        }
        fs::write(path, contents).expect("write fixture file");
    }

    /// Every call of the fake `cargo` so far, one line of arguments each.
    pub fn cargo_log(&self) -> Vec<String> {
        fs::read_to_string(self.path("cargo.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// The environment of a run in the workspace root: `$CARGO` is the fake `cargo`,
    /// stdout is not a terminal and `NO_COLOR` is unset.
    pub fn env(&self) -> Env {
        Env {
            current_dir: Some(self.root()),
            cargo: Some(self.cargo().into_os_string()),
            no_color: None,
            stdout_is_terminal: false,
        }
    }

    /// `cargo foundry <args>` in the workspace root with the given rules.
    pub fn run(&self, registry: &Registry, args: &[&str]) -> Run {
        run(registry, &CheckOptions::default(), &self.env(), args)
    }

    /// `cargo foundry check --format json` in the workspace root, expecting `code`.
    pub fn check_json(&self, registry: &Registry, code: u8) -> Value {
        self.run(registry, &["check", "--format", "json"])
            .expect_code(code)
            .json()
    }

    /// A workspace in a new git repository on branch `main`, with `config` as
    /// `foundry.toml` when given, and one commit of every file.
    pub fn repo(config: Option<&str>) -> Self {
        let fixture = Self::new();
        if let Some(config) = config {
            fixture.write("ws/foundry.toml", config);
        }
        fixture.git(&["init", "-q", "-b", "main"]);
        fixture.commit("base");
        fixture
    }

    /// Runs `git <args>` in the workspace root, expecting success, and returns stdout.
    pub fn git(&self, args: &[&str]) -> String {
        git_in(&self.root(), args)
    }

    /// Commits every file in the workspace.
    pub fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", message]);
    }

    /// Writes `config` to `foundry.toml` in the workspace root.
    pub fn write_config(&self, config: &str) {
        self.write("ws/foundry.toml", config);
    }

    /// `cargo foundry policy-diff --base <base> --format json` in the workspace root,
    /// expecting `code`.
    pub fn policy_diff_json(&self, registry: &Registry, base: &str, code: u8) -> Value {
        self.run(
            registry,
            &["policy-diff", "--base", base, "--format", "json"],
        )
        .expect_code(code)
        .json()
    }

    /// The built binary, run as `cargo-foundry foundry <args>` in the workspace root
    /// with `$CARGO` set to the fake `cargo`.
    pub fn binary(&self, args: &[&str]) -> Command {
        let mut cmd = binary(args);
        cmd.current_dir(self.root()).env("CARGO", self.cargo());
        cmd
    }
}

/// Installs the fake tool (`examples/fake_tool.rs`) at `path`. It logs each call's
/// arguments to `log`, and runs `real` only when the first argument is `pass`, or always
/// when `pass` is `*`. The paths are in its config file, so it needs no variables.
pub fn install_fake(path: &Path, log: &Path, real: &Path, pass: &str) {
    // `cargo test` builds examples into `examples/`, next to the `cargo-foundry` binary.
    let fake = Path::new(env!("CARGO_BIN_EXE_cargo-foundry"))
        .with_file_name(format!("examples/fake_tool{EXE_SUFFIX}"));
    fs::create_dir_all(path.parent().expect("parent folder")).expect("create directory");
    // A link opens no file for writing, so Linux cannot fail to run it as "text file
    // busy" while another thread forks. Copy when no link can be made, as across drives.
    fs::hard_link(&fake, path)
        .or_else(|_| fs::copy(&fake, path).map(drop))
        .unwrap_or_else(|err| {
            panic!(
                "copy {}: {err}. Run plain `cargo test`, or `cargo build --example fake_tool` first.",
                fake.display()
            )
        });
    let config = format!("{}\n{}\n{pass}\n", log.display(), real.display());
    fs::write(path.with_extension("txt"), config).expect("write the fake's config");
}

/// The built binary, run as `cargo-foundry foundry <args>` with `NO_COLOR` unset.
pub fn binary(args: &[&str]) -> Command {
    let mut cmd = Command::cargo_bin("cargo-foundry").expect("binary is built");
    cmd.env_remove("NO_COLOR").arg("foundry").args(args);
    cmd
}

/// `git <args>` in `dir`, without the user's git config, expecting success; returns
/// stdout.
pub fn git_in(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("UTF-8 git output")
}

/// Check options that skip the named rules.
pub fn skipping(ids: &[&'static str]) -> CheckOptions {
    CheckOptions {
        skip: ids.iter().copied().map(RuleId::new).collect(),
    }
}

/// What one run printed and returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub code: u8,
    pub stdout: String,
    pub stderr: String,
}

impl Run {
    /// Asserts the exit code and returns the run.
    pub fn expect_code(self, code: u8) -> Self {
        assert_eq!(self.code, code, "{self:#?}");
        self
    }

    /// Parses stdout as exactly one JSON document with `"schema-version": 1`
    /// (DES-0001 R-023).
    pub fn json(&self) -> Value {
        let value: Value = serde_json::from_str(&self.stdout)
            .unwrap_or_else(|err| panic!("not one JSON document ({err}):\n{}", self.stdout));
        assert_eq!(value["schema-version"], 1, "{value:#}");
        value
    }
}

/// `cargo foundry <args>` through [`cargo_foundry::run`].
pub fn run(registry: &Registry, options: &CheckOptions, env: &Env, args: &[&str]) -> Run {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let argv = ["cargo-foundry", "foundry"].iter().chain(args).copied();
    let code = cargo_foundry::run(argv, registry, options, env, &mut stdout, &mut stderr);
    Run {
        code,
        stdout: String::from_utf8(stdout).expect("UTF-8 stdout"),
        stderr: String::from_utf8(stderr).expect("UTF-8 stderr"),
    }
}

/// The result of `rule` in a JSON report.
pub fn result<'a>(report: &'a Value, rule: &str) -> &'a Value {
    report["results"]
        .as_array()
        .and_then(|results| results.iter().find(|result| result["rule"] == rule))
        .unwrap_or_else(|| panic!("no result for {rule} in {report:#}"))
}

/// The `rule` field of each result in a JSON report.
pub fn result_ids(report: &Value) -> Vec<&str> {
    report["results"]
        .as_array()
        .expect("results")
        .iter()
        .filter_map(|result| result["rule"].as_str())
        .collect()
}
