//! End-to-end tests of `cargo foundry check` (DES-0001 sections 3.2.1, 3.2.3, 3.2.4).
//!
//! `integrity.policy-weakening` with a `base` that does not resolve, or outside a git
//! work tree, cannot complete, so these tests use it for `error` results. The Cargo
//! shim exits 0 for tool commands, so the tool rules pass unless a test sets a shim
//! behavior. Rule-specific behavior is tested in a file per rule, for example
//! `tests/arch.rs`.

#![cfg(unix)]

mod support;

use std::fs;

use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::{Value, json};
use support::{Fixture, is_empty_dir, json_document};

/// Every rule disabled, so a valid config with no results.
const ALL_ALLOW: &str = r#"schema-version = 1

[rules]
"arch.crate-dependency" = "allow"
"integrity.policy-weakening" = "allow"
"tool.clippy" = "allow"
"tool.fmt" = "allow"
"tool.test" = "allow"
"#;

/// Every rule at `warn`, so failures and errors never fail the check.
const ALL_WARN: &str = r#"schema-version = 1

[rules]
"arch.crate-dependency" = "warn"
"integrity.policy-weakening" = { level = "warn", base = "refs/does-not-exist" }
"tool.clippy" = "warn"
"tool.fmt" = "warn"
"tool.test" = "warn"
"#;

/// Runs `check --format json` and returns the exit code and the parsed document.
fn check_json(cmd: &mut Command) -> (i32, Value) {
    let output = cmd.output().expect("run cargo-foundry");
    let code = output.status.code().expect("exit code");
    (code, json_document(&output.stdout))
}

// DES-0001 T-002
#[test]
fn uses_the_root_config_from_a_member_crate() {
    let fixture = Fixture::with_config(ALL_WARN);
    let stray = "this is = not [valid\n";
    fixture.write("ws/crates/a/foundry.toml", stray);

    let from_member = fixture
        .foundry(&["check", "--format", "json"])
        .current_dir(fixture.root().join("crates/a"))
        .assert()
        .code(0)
        .get_output()
        .stdout
        .clone();
    let manifest = fixture.root().join("crates/a/Cargo.toml");
    let manifest = manifest.to_str().expect("UTF-8 path");
    let from_elsewhere = fixture
        .foundry(&["check", "--format", "json", "--manifest-path", manifest])
        .current_dir(fixture.path("elsewhere"))
        .assert()
        .code(0)
        .get_output()
        .stdout
        .clone();

    assert_eq!(from_member, from_elsewhere);
    let report = json_document(&from_member);
    assert_eq!(report["results"].as_array().map(Vec::len), Some(5));
    assert_eq!(
        fs::read_to_string(fixture.path("ws/crates/a/foundry.toml")).expect("stray file"),
        stray
    );
    let log: Vec<String> = fixture
        .shim_log()
        .into_iter()
        .filter(|line| line.starts_with("locate-project "))
        .collect();
    assert!(log[0].starts_with("locate-project --workspace --message-format plain"));
    assert!(
        log[1].ends_with(&format!("--manifest-path {manifest}")),
        "{log:?}"
    );
}

// DES-0001 T-003
#[test]
fn outside_a_cargo_project_is_a_config_error() {
    let fixture = Fixture::new();
    let empty = fixture.path("elsewhere");

    fixture
        .foundry(&["check"])
        .current_dir(&empty)
        .assert()
        .code(2)
        .stdout(predicate::str::contains("no Cargo workspace found"));

    let (code, report) = check_json(
        fixture
            .foundry(&["check", "--format", "json"])
            .current_dir(&empty),
    );
    assert_eq!(code, 2);
    assert_eq!(report["schema-version"], 1);
    assert_eq!(report["status"], "config-error");
    let error = &report["errors"][0];
    for field in ["file", "line", "column", "key"] {
        assert_eq!(error[field], Value::Null, "{field}");
    }
    let message = error["message"].as_str().expect("message");
    assert!(
        message.starts_with("no Cargo workspace found: "),
        "{message}"
    );
    assert!(is_empty_dir(&empty));
}

// DES-0001 T-004
#[test]
fn missing_config_suggests_init() {
    let fixture = Fixture::new();

    fixture.foundry(&["check"]).assert().code(2).stdout(
        predicate::str::contains("foundry.toml")
            .and(predicate::str::contains("cargo foundry init")),
    );

    let (code, report) = check_json(&mut fixture.foundry(&["check", "--format", "json"]));
    assert_eq!(code, 2);
    assert_eq!(report["status"], "config-error");
    let errors = report["errors"].as_array().expect("errors");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["file"], "foundry.toml");
    assert!(
        errors[0]["help"]
            .as_str()
            .is_some_and(|help| help.contains("cargo foundry init"))
    );
    assert!(!fixture.root().join("foundry.toml").exists());
}

// DES-0001 T-017
#[test]
fn config_error_stops_the_run() {
    let fixture = Fixture::with_config(
        r#"schema-version = 1
colour = true

[rules]
"integrity.policy-weakening" = "allow"

[[architecture.boundaries]]
from = "a"
deny = ["b"]
"#,
    );
    fixture.add_crate("b", &[]);
    fixture.add_crate("a", &["b"]);

    let (code, report) = check_json(&mut fixture.foundry(&["check", "--format", "json"]));
    assert_eq!(code, 2);
    assert_eq!(report["schema-version"], 1);
    assert_eq!(report["status"], "config-error");
    assert!(report.get("results").is_none(), "{report}");
    let errors = report["errors"].as_array().expect("errors");
    assert_eq!(errors.len(), 1, "{report}");
    assert_eq!(errors[0]["file"], "foundry.toml");
    assert_eq!(errors[0]["key"], "colour");
    assert_eq!(errors[0]["line"], 2);
    assert_eq!(errors[0]["column"], 1);

    let log = fixture.shim_log();
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(log[0].starts_with("locate-project "), "{log:?}");
}

// DES-0001 T-020
#[test]
fn a_rule_that_cannot_complete_is_an_error() {
    let fixture = Fixture::with_config(
        r#"schema-version = 1

[rules]
"arch.crate-dependency" = "allow"
"integrity.policy-weakening" = { level = "deny", base = "refs/does-not-exist" }
"tool.clippy" = "allow"
"tool.fmt" = "allow"
"tool.test" = "allow"
"#,
    );
    fixture.commit_base();

    let (code, report) = check_json(&mut fixture.foundry(&["check", "--format", "json"]));
    assert_eq!(code, 1);
    assert_eq!(report["status"], "failed");
    let results = report["results"].as_array().expect("results");
    assert_eq!(results.len(), 1);
    let result = &results[0];
    assert_eq!(result["rule"], "integrity.policy-weakening");
    assert_eq!(result["level"], "deny");
    assert_eq!(result["status"], "error");
    assert!(result["error"].as_str().is_some_and(|e| !e.is_empty()));
    let help = result["error-help"].as_str().expect("error-help");
    assert!(help.contains("git fetch"), "{help}");
    assert_eq!(result["diagnostics"], json!([]));

    fixture
        .foundry(&["check"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains(
            "ERROR  integrity.policy-weakening  (deny)",
        ));
}

// DES-0001 T-028
#[test]
fn passes_with_nothing_to_report() {
    let fixture = Fixture::with_config(ALL_ALLOW);

    let (code, report) = check_json(&mut fixture.foundry(&["check", "--format", "json"]));
    assert_eq!(code, 0);
    assert_eq!(report["status"], "passed");
    assert_eq!(report["results"], json!([]));
    assert_eq!(
        report["disabled"],
        json!([
            "arch.crate-dependency",
            "integrity.policy-weakening",
            "tool.clippy",
            "tool.fmt",
            "tool.test"
        ])
    );

    fixture
        .foundry(&["check"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains("Result: PASSED."));
}

// DES-0001 T-029: `warn` errors are reported in full but do not fail the check.
#[test]
fn warn_errors_do_not_change_the_exit_code() {
    // A boundary over a broken manifest makes `arch.crate-dependency` an error too.
    let fixture = Fixture::with_config(&format!(
        "{ALL_WARN}\n[[architecture.boundaries]]\nfrom = \"a\"\ndeny = [\"b\"]\n"
    ));
    fixture.write("ws/crates/a/Cargo.toml", "[package\n");
    // Missing tools, and a test run that is killed, make the tool rules errors.
    fixture.behave(
        r#"case "$*" in
  "clippy --version"|"fmt --version") exit 1 ;;
  "test --workspace") kill -9 $$ ;;
esac
"#,
    );

    let (code, report) = check_json(&mut fixture.foundry(&["check", "--format", "json"]));
    assert_eq!(code, 0);
    assert_eq!(report["status"], "passed");
    let results = report["results"].as_array().expect("results");
    assert_eq!(results.len(), 5);
    for result in results {
        assert_eq!(result["level"], "warn", "{result}");
        assert_eq!(result["status"], "error", "{result}");
        assert!(result["error"].as_str().is_some_and(|e| !e.is_empty()));
    }

    let output = fixture.foundry(&["check"]).assert().code(0);
    let stdout = String::from_utf8_lossy(&output.get_output().stdout).into_owned();
    for result in results {
        let rule = result["rule"].as_str().expect("rule");
        // A multi-line reason continues on indented lines below the ERROR line.
        let reason = result["error"].as_str().expect("reason");
        let reason = reason.lines().next().unwrap_or_default();
        let line = stdout
            .lines()
            .find(|line| line.starts_with("ERROR") && line.contains(rule))
            .unwrap_or_else(|| panic!("no ERROR line for {rule} in\n{stdout}"));
        assert!(line.contains("(warn)") && line.ends_with(reason), "{line}");
    }
}

// DES-0001 T-030: JSON mode prints one document and nothing else on stdout.
#[test]
fn json_mode_prints_one_document() {
    let fixture = Fixture::with_config(ALL_WARN);
    let output = fixture
        .foundry(&["check", "--format", "json"])
        .output()
        .expect("run cargo-foundry");
    let report = json_document(&output.stdout);
    for field in [
        "schema-version",
        "status",
        "summary",
        "results",
        "disabled",
        "disabled-notes",
        "unused-exceptions",
    ] {
        assert!(report.get(field).is_some(), "no {field} in {report}");
    }
}

// DES-0001 T-033
#[test]
fn runs_the_cargo_the_user_chose() {
    let fixture = Fixture::with_config(ALL_ALLOW);
    let path = format!(
        "{}:{}",
        fixture.path("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );

    fixture.foundry(&["check"]).assert().code(0);
    assert_eq!(fixture.shim_log().len(), 1);

    fixture
        .foundry(&["check"])
        .env_remove("CARGO")
        .env("PATH", &path)
        .assert()
        .code(0);
    assert_eq!(fixture.shim_log().len(), 2);

    fixture
        .foundry(&["check"])
        .env("CARGO", "")
        .env("PATH", &path)
        .assert()
        .code(0);
    let log = fixture.shim_log();
    assert_eq!(log.len(), 3);
    assert!(log.iter().all(|line| line.starts_with("locate-project ")));

    fixture
        .foundry(&["check"])
        .env("CARGO", fixture.path("no-such-cargo"))
        .assert()
        .code(2)
        .stdout(predicate::str::contains("no Cargo workspace found"));
    assert_eq!(fixture.shim_log().len(), 3);
}

// DES-0001 T-032: `check`, `explain` and `init` give the same results without a network.
#[test]
fn works_without_a_network() {
    if !cfg!(target_os = "linux") {
        eprintln!("skipped: `unshare -rn` needs Linux");
        return;
    }
    let unshare_works = std::process::Command::new("unshare")
        .args(["-rn", "true"])
        .status()
        .is_ok_and(|status| status.success());
    if !unshare_works {
        eprintln!("skipped: `unshare -rn true` failed in this environment");
        return;
    }
    let fixture = Fixture::with_config(ALL_WARN);
    let binary = assert_cmd::cargo::cargo_bin("cargo-foundry");
    for args in [&["check", "--format", "json"][..], &["explain", "tool.fmt"]] {
        let normal = fixture.foundry(args).output().expect("normal run");
        let mut offline = std::process::Command::new("unshare");
        offline
            .arg("-rn")
            .arg(&binary)
            .arg("foundry")
            .args(args)
            .current_dir(fixture.root())
            .env("CARGO", fixture.shim())
            .env("REAL_CARGO", env!("CARGO"))
            .env("SHIM_LOG", fixture.path("shim.log"));
        let offline = offline.output().expect("offline run");
        assert_eq!(offline.status.code(), normal.status.code(), "{args:?}");
        assert_eq!(offline.stdout, normal.stdout, "{args:?}");
    }

    // `init` writes a file, so each run gets its own workspace.
    let normal = Fixture::new();
    normal.foundry(&["init"]).assert().code(0);
    let offline = Fixture::new();
    let status = std::process::Command::new("unshare")
        .arg("-rn")
        .arg(&binary)
        .args(["foundry", "init"])
        .current_dir(offline.root())
        .env("CARGO", offline.shim())
        .env("REAL_CARGO", env!("CARGO"))
        .env("SHIM_LOG", offline.path("shim.log"))
        .status()
        .expect("offline init");
    assert_eq!(status.code(), Some(0));
    assert_eq!(
        fs::read(offline.root().join("foundry.toml")).expect("offline file"),
        fs::read(normal.root().join("foundry.toml")).expect("normal file")
    );
}
