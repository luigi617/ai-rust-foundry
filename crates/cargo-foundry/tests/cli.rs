//! End-to-end tests of the command line surface (DES-0001 R-001, R-002).

use assert_cmd::Command;
use predicates::prelude::*;

/// The built binary, invoked the way Cargo invokes it: `foundry` comes first.
fn foundry() -> Command {
    let mut cmd = Command::cargo_bin("cargo-foundry").expect("binary is built");
    cmd.arg("foundry");
    cmd
}

/// Asserts a usage error: exit 2, a message on stderr and nothing on stdout.
fn assert_usage_error(cmd: &mut Command) {
    cmd.assert()
        .code(2)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::starts_with("error:"));
}

// DES-0001 T-001
#[test]
fn unknown_subcommand_is_a_usage_error() {
    assert_usage_error(foundry().arg("nosuchcommand"));
}

// DES-0001 T-001
#[test]
fn invalid_format_is_a_usage_error() {
    assert_usage_error(foundry().args(["check", "--format", "xml"]));
}

// DES-0001 T-001
#[test]
fn missing_foundry_first_argument_is_a_usage_error() {
    let mut cmd = Command::cargo_bin("cargo-foundry").expect("binary is built");
    assert_usage_error(cmd.arg("check"));
}

// DES-0001 R-002: invalid arguments.
#[test]
fn explain_without_rule_id_is_a_usage_error() {
    assert_usage_error(foundry().arg("explain"));
}

// DES-0001 R-002: invalid arguments.
#[test]
fn unknown_flag_is_a_usage_error() {
    assert_usage_error(foundry().args(["init", "--no-such-flag"]));
}

// DES-0001 T-005, T-007, T-028 (subcommands exist; R-001)
#[test]
fn subcommands_exist() {
    for sub in ["check", "explain", "init"] {
        foundry()
            .args([sub, "--help"])
            .assert()
            .success()
            .stdout(predicate::str::contains(format!("cargo foundry {sub}")));
    }
}

// DES-0001 R-001: the documented options are accepted. Outside a Cargo project they get
// past argument parsing and stop at the missing workspace, not at a usage error.
#[test]
fn documented_options_are_accepted() {
    let dir = tempfile::tempdir().expect("temporary directory");
    for args in [
        &[
            "check",
            "--format",
            "human",
            "--manifest-path",
            "Cargo.toml",
        ][..],
        &["check", "--format", "json"],
    ] {
        foundry()
            .current_dir(dir.path())
            .args(args)
            .assert()
            .code(2)
            .stdout(predicate::str::contains("no Cargo workspace found"))
            .stderr(predicate::str::is_empty());
    }
    foundry()
        .current_dir(dir.path())
        .args(["init", "--manifest-path", "Cargo.toml"])
        .assert()
        .code(2)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("no Cargo workspace found"));
}

// DES-0001 section 3.2.1: `cargo foundry --help | --version`.
#[test]
fn help_and_version_succeed() {
    foundry()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("check").and(predicate::str::contains("explain")));
    foundry()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains(env!("CARGO_PKG_VERSION")));
}
