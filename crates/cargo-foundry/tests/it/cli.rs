use std::io::{self, Write};

use predicates::prelude::*;
use serde_json::json;

use crate::rules;
use crate::support::{Fixture, binary, run};
use foundry_core::CheckOptions;

/// Asserts a usage error: exit 2, usage of `cargo foundry` on stderr and nothing on
/// stdout.
fn assert_usage_error(cmd: &mut assert_cmd::Command) {
    assert_usage_error_with(cmd, "Usage: cargo foundry");
}

/// Asserts a usage error whose stderr contains the usage line `usage`.
fn assert_usage_error_with(cmd: &mut assert_cmd::Command, usage: &str) {
    cmd.assert()
        .code(2)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::starts_with("error:").and(predicate::str::contains(usage)));
}

// DES-0001 T-001: an unknown subcommand.
#[test]
fn unknown_subcommand_is_a_usage_error() {
    assert_usage_error(&mut binary(&["nosuchcommand"]));
}

// DES-0001 T-001: `check --format xml`.
#[test]
fn invalid_format_is_a_usage_error() {
    assert_usage_error(&mut binary(&["check", "--format", "xml"]));
    assert_usage_error(&mut binary(&["explain", "test.pass", "--format", "xml"]));
}

// DES-0001 T-001: other invalid arguments.
#[test]
fn other_invalid_arguments_are_usage_errors() {
    assert_usage_error(&mut binary(&["check", "--no-such-flag"]));
    assert_usage_error(&mut binary(&["explain"]));
    assert_usage_error(&mut binary(&["init"]));
    let mut without_foundry = assert_cmd::Command::cargo_bin("cargo-foundry").expect("binary");
    assert_usage_error_with(without_foundry.arg("check"), "Usage: cargo <COMMAND>");
}

// DES-0001 T-001: usage errors through the library entry point, too.
#[test]
fn library_entry_point_reports_usage_errors() {
    let fixture = Fixture::new();
    let run = fixture.run(&rules::all(), &["check", "--format", "xml"]);
    assert_eq!(run.code, 2);
    assert!(run.stdout.is_empty(), "{}", run.stdout);
    assert!(run.stderr.starts_with("error:"), "{}", run.stderr);
    assert!(
        run.stderr.contains("Usage: cargo foundry"),
        "{}",
        run.stderr
    );
}

// DES-0001 T-001: only `check` and `explain` exist, so `help`, `--version` and `-V` are
// usage errors too.
#[test]
fn help_subcommand_and_version_are_usage_errors() {
    assert_usage_error(&mut binary(&["help"]));
    assert_usage_error(&mut binary(&["--version"]));
    assert_usage_error(&mut binary(&["-V"]));
    let mut without_foundry = assert_cmd::Command::cargo_bin("cargo-foundry").expect("binary");
    assert_usage_error_with(without_foundry.arg("help"), "Usage: cargo <COMMAND>");
}

// DES-0001 R-001: `check` and `explain` exist, and `--help` prints to stdout.
#[test]
fn subcommands_and_help() {
    for sub in ["check", "explain"] {
        binary(&[sub, "--help"])
            .assert()
            .success()
            .stdout(predicate::str::contains(format!("cargo foundry {sub}")));
    }
    binary(&["--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("check").and(predicate::str::contains("explain")));
}

/// A writer whose every write fails.
struct Broken;

impl Write for Broken {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("broken pipe"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// `cargo foundry <args>` with `env`, writing stdout to a `Vec` and stderr to [`Broken`].
fn run_without_stderr(env: &cargo_foundry::Env, args: &[&str]) -> (u8, String) {
    let mut stdout = Vec::new();
    let argv = ["cargo-foundry", "foundry"].iter().chain(args).copied();
    let registry = rules::registry(&["test.pass"]);
    let options = CheckOptions::default();
    let code = cargo_foundry::run(argv, &registry, &options, env, &mut stdout, &mut Broken);
    (code, String::from_utf8(stdout).expect("UTF-8 stdout"))
}

// DES-0001 R-023: stderr is best-effort; when it cannot be written, stdout still has the
// one JSON document and the exit code is unchanged.
#[test]
fn stderr_failure_keeps_the_document_and_the_exit_code() {
    let fixture = Fixture::new();
    let elsewhere = cargo_foundry::Env {
        current_dir: Some(fixture.path("elsewhere")),
        ..fixture.env()
    };
    for args in [
        &["check", "--format", "json"][..],
        &["explain", "test.nope", "--format", "json"],
    ] {
        let (code, stdout) = run_without_stderr(&elsewhere, args);
        assert_eq!(code, 2, "{args:?}");
        let document: serde_json::Value = serde_json::from_str(&stdout).expect("one document");
        assert_eq!(document["status"], "config-error", "{args:?}");
    }
    assert_eq!(run_without_stderr(&elsewhere, &["nosuchcommand"]).0, 2);
}

// When stdout cannot be written, the report was not delivered: stderr says so, exit 2.
#[test]
fn stdout_failure_is_reported_and_exits_2() {
    let cases = [
        (vec!["test.pass"], "schema-version = 1\n"),
        (vec!["test.fails"], "schema-version = 1\n"),
        (vec!["test.pass"], "color = 1\n"),
    ];
    for (ids, config) in cases {
        let fixture = Fixture::with_config(config);
        let registry = rules::registry(&ids);
        for args in [&["check"][..], &["check", "--format", "json"]] {
            let mut stderr = Vec::new();
            let argv = ["cargo-foundry", "foundry"].iter().chain(args).copied();
            let options = CheckOptions::default();
            let env = fixture.env();
            let actual =
                cargo_foundry::run(argv, &registry, &options, &env, &mut Broken, &mut stderr);
            assert_eq!(actual, 2, "{ids:?} {args:?}");
            let stderr = String::from_utf8(stderr).expect("UTF-8 stderr");
            assert_eq!(stderr, "error: could not write the output: broken pipe\n");
        }
    }
}

const LOCATE: &str = "locate-project --workspace --message-format plain";

// DES-0001 T-002: with `$CARGO` set, `$CARGO` is called.
#[test]
fn cargo_variable_selects_cargo() {
    let fixture = Fixture::new();
    fixture.binary(&["check"]).assert().success();
    assert_eq!(fixture.cargo_log(), [LOCATE]);
}

// DES-0001 T-002: with `$CARGO` unset or empty, `cargo` from `PATH` is called.
#[test]
fn unset_or_empty_cargo_variable_uses_cargo_from_path() {
    let path = std::env::var_os("PATH").unwrap_or_default();
    for empty in [false, true] {
        let fixture = Fixture::new();
        let dirs = std::iter::once(fixture.path("bin")).chain(std::env::split_paths(&path));
        let mut cmd = fixture.binary(&["check"]);
        cmd.env("PATH", std::env::join_paths(dirs).expect("valid PATH"));
        if empty {
            cmd.env("CARGO", "");
        } else {
            cmd.env_remove("CARGO");
        }
        cmd.assert().success();
        assert_eq!(fixture.cargo_log(), [LOCATE], "empty: {empty}");
    }
}

// DES-0001 T-002: `--manifest-path` is passed to `cargo locate-project`.
#[test]
fn manifest_path_is_passed_to_cargo() {
    let fixture = Fixture::new();
    let manifest = fixture.root().join("Cargo.toml");
    let manifest = manifest.to_str().expect("UTF-8 path");
    fixture
        .binary(&["check", "--manifest-path", manifest])
        .current_dir(fixture.path("elsewhere"))
        .assert()
        .success();
    assert_eq!(
        fixture.cargo_log(),
        [format!("{LOCATE} --manifest-path {manifest}")]
    );
}

// DES-0001 T-004: `check` in an empty folder.
#[test]
fn no_workspace_exits_2() {
    let fixture = Fixture::new();
    fixture
        .binary(&["check"])
        .current_dir(fixture.path("elsewhere"))
        .assert()
        .code(2)
        .stdout(predicate::str::contains("no Cargo workspace found"));
}

// DES-0001 T-004: in JSON mode the run prints one `config-error` document, and no rule
// runs.
#[test]
fn no_workspace_in_json_is_one_config_error_document() {
    let fixture = Fixture::new();
    let env = cargo_foundry::Env {
        current_dir: Some(fixture.path("elsewhere")),
        ..fixture.env()
    };
    let registry = rules::registry(&["test.touch"]);
    let run = run(
        &registry,
        &CheckOptions::default(),
        &env,
        &["check", "--format", "json"],
    );
    let document = run.expect_code(2).json();
    assert_eq!(document["status"], "config-error");
    let errors = document["errors"].as_array().expect("errors");
    assert_eq!(errors.len(), 1, "{document:#}");
    let error = &errors[0];
    assert_eq!(
        (
            &error["file"],
            &error["line"],
            &error["column"],
            &error["key"]
        ),
        (&json!(null), &json!(null), &json!(null), &json!(null))
    );
    assert_eq!(error["message"], "no Cargo workspace found");
    assert!(!fixture.path("elsewhere").join(rules::MARKER).exists());
}

// DES-0001 T-004 (R-025): the report is the same in every empty folder and names no
// absolute path; Cargo's own reason, which does, goes to stderr.
#[test]
fn no_workspace_report_is_the_same_everywhere() {
    let fixture = Fixture::new();
    fixture.write("other/empty/.keep", "");
    let reports: Vec<_> = ["elsewhere", "other/empty"]
        .into_iter()
        .map(|dir| {
            let env = cargo_foundry::Env {
                current_dir: Some(fixture.path(dir)),
                ..fixture.env()
            };
            let run = run(
                &rules::all(),
                &CheckOptions::default(),
                &env,
                &["check", "--format", "json"],
            )
            .expect_code(2);
            assert!(run.stderr.contains("Cargo.toml"), "{}", run.stderr);
            run.stdout
        })
        .collect();
    assert_eq!(reports[0], reports[1]);
    let tmp = fixture.path("").to_string_lossy().into_owned();
    let tmp = tmp.trim_end_matches('/');
    assert!(!reports[0].contains(tmp), "{}", reports[0]);
}

// DES-0001 T-004, R-023: without a readable current directory, `check` finds no
// workspace and still prints one `config-error` document.
#[test]
fn unreadable_current_directory_is_no_workspace() {
    let fixture = Fixture::new();
    let env = cargo_foundry::Env {
        current_dir: None,
        ..fixture.env()
    };
    let document = run(
        &rules::all(),
        &CheckOptions::default(),
        &env,
        &["check", "--format", "json"],
    )
    .expect_code(2)
    .json();
    assert_eq!(document["status"], "config-error");
    assert_eq!(document["errors"][0]["message"], "no Cargo workspace found");
    assert!(fixture.cargo_log().is_empty(), "cargo was called");
}

// DES-0001 R-003: `--manifest-path` does not need the current directory.
#[test]
fn manifest_path_works_without_a_current_directory() {
    let fixture = Fixture::new();
    let env = cargo_foundry::Env {
        current_dir: None,
        ..fixture.env()
    };
    let manifest = fixture.root().join("Cargo.toml");
    let manifest = manifest.to_str().expect("UTF-8 path");
    run(
        &rules::registry(&["test.pass"]),
        &CheckOptions::default(),
        &env,
        &["check", "--format", "json", "--manifest-path", manifest],
    )
    .expect_code(0);
}
