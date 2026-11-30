//! End-to-end tests of `tool.clippy`, `tool.fmt` and `tool.test` (DES-0003 section 5).
//!
//! Most tests use the Cargo shim from `support` as a fake cargo. The tests marked "real
//! cargo" run the real `cargo fmt`, `cargo clippy` and `cargo test` on a tiny workspace.

#![cfg(unix)]

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use assert_cmd::Command;
use serde_json::Value;
use support::{Fixture, json_document};

/// Only the tool rules run, at their default levels.
const TOOLS_ONLY: &str = r#"schema-version = 1
[rules]
"arch.crate-dependency" = "allow"
"integrity.policy-weakening" = "allow"
"#;

const CLIPPY: &str = "clippy --workspace --all-targets -- -D warnings";
const FMT: &str = "fmt --all -- --check";
const TEST: &str = "test --workspace";

/// Every call the tool rules make when all three are enabled, in order.
const ALL_CALLS: [&str; 5] = ["clippy --version", CLIPPY, "fmt --version", FMT, TEST];

fn tools_fixture(extra_rules: &str) -> Fixture {
    Fixture::with_config(&format!("{TOOLS_ONLY}{extra_rules}"))
}

/// Runs the command and returns the exit code, the parsed JSON report and stderr.
fn run_json(cmd: &mut Command) -> (i32, Value, String) {
    let output = cmd.output().expect("run cargo-foundry");
    let code = output.status.code().expect("exit code");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    (code, json_document(&output.stdout), stderr)
}

fn check_json(fixture: &Fixture) -> (i32, Value) {
    let (code, report, _) = run_json(&mut fixture.foundry(&["check", "--format", "json"]));
    (code, report)
}

/// The result of rule `id`.
fn result<'r>(report: &'r Value, id: &str) -> &'r Value {
    report["results"]
        .as_array()
        .expect("results")
        .iter()
        .find(|result| result["rule"] == id)
        .unwrap_or_else(|| panic!("no result for {id} in {report}"))
}

/// The status of each result, in report order.
fn statuses(report: &Value) -> Vec<(String, String)> {
    report["results"]
        .as_array()
        .expect("results")
        .iter()
        .map(|result| {
            let field = |name: &str| result[name].as_str().expect(name).to_owned();
            (field("rule"), field("status"))
        })
        .collect()
}

/// The single diagnostic of a `failed` result.
fn failure<'r>(report: &'r Value, id: &str) -> &'r Value {
    let result = result(report, id);
    assert_eq!(result["status"], "failed", "{result}");
    let diagnostics = result["diagnostics"].as_array().expect("diagnostics");
    assert_eq!(diagnostics.len(), 1, "{result}");
    &diagnostics[0]
}

/// Asserts the parts of a tool diagnostic that never vary (R-016, R-017).
fn assert_tool_diagnostic(diagnostic: &Value, command: &str, help: &str) {
    let message = diagnostic["message"].as_str().expect("message");
    let prefix = format!("`cargo {command}` exited with code ");
    assert!(
        message
            .strip_prefix(&prefix)
            .is_some_and(|code| code.parse::<i32>().is_ok_and(|code| code != 0)),
        "{message}"
    );
    assert_eq!(diagnostic["location"], Value::Null);
    assert_eq!(diagnostic["help"], help);
}

const FMT_HELP: &str =
    "Run `cargo fmt --all` to format the code, then run `cargo foundry check` again.";
const CLIPPY_HELP: &str = "Fix the errors and warnings shown above. Some can be fixed with \
     `cargo clippy --fix`. Run `cargo clippy --workspace --all-targets -- -D warnings` to see \
     the full output.";
const TEST_HELP: &str = "Fix the failing tests or build errors shown above. Run \
     `cargo test --workspace` to see the full output.";

/// The workspace root as the shim records it.
fn physical_root(fixture: &Fixture) -> PathBuf {
    fs::canonicalize(fixture.root()).expect("canonical root")
}

// DES-0003 T-002
#[test]
fn runs_the_exact_commands_in_the_root_with_the_callers_environment() {
    let fixture = tools_fixture("");
    fixture
        .foundry(&["check"])
        .env("FOO", "bar")
        .env("RUSTFLAGS", "-Cdebuginfo=0")
        .env("CARGO_TERM_COLOR", "always")
        .write_stdin("input that must not reach the tools\n")
        .assert()
        .code(0);

    let calls = fixture.tool_calls();
    let args: Vec<&str> = calls.iter().map(|call| call.args.as_str()).collect();
    assert_eq!(args, ALL_CALLS);
    let root = physical_root(&fixture);
    for call in &calls {
        assert_eq!(call.cwd, root, "{call:?}");
        assert_eq!(call.foo, "bar", "{call:?}");
        assert_eq!(call.rustflags, "-Cdebuginfo=0", "{call:?}");
        assert_eq!(call.color, "never", "{call:?}");
        assert_eq!(call.stdin, "", "{call:?}");
    }
}

// DES-0003 T-003
#[test]
fn runs_in_the_root_when_started_from_a_member() {
    let fixture = tools_fixture("");
    fixture
        .foundry(&["check"])
        .current_dir(fixture.root().join("crates/a"))
        .assert()
        .code(0);
    let manifest = fixture.root().join("crates/a/Cargo.toml");
    let manifest = manifest.to_str().expect("UTF-8 path");
    fixture
        .foundry(&["check", "--manifest-path", manifest])
        .current_dir(fixture.path("elsewhere"))
        .assert()
        .code(0);

    let calls = fixture.tool_calls();
    assert_eq!(calls.len(), 2 * ALL_CALLS.len());
    let root = physical_root(&fixture);
    assert!(calls.iter().all(|call| call.cwd == root), "{calls:?}");
}

// DES-0003 T-004
#[test]
fn uses_cargo_from_path_without_the_cargo_variable() {
    let fixture = tools_fixture("");
    let path = format!(
        "{}:{}",
        fixture.path("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    fixture
        .foundry(&["check"])
        .env_remove("CARGO")
        .env("PATH", path)
        .assert()
        .code(0);
    assert_eq!(fixture.tool_args(), ALL_CALLS);
}

// DES-0003 T-010
#[test]
fn missing_rustfmt_is_an_error_and_other_rules_still_run() {
    let fixture = tools_fixture("");
    fixture.behave("case \"$*\" in \"fmt --version\") exit 1 ;; esac\n");

    let (code, report) = check_json(&fixture);
    assert_eq!(code, 1);
    let fmt = result(&report, "tool.fmt");
    assert_eq!(fmt["status"], "error", "{fmt}");
    assert!(
        fmt["error-help"]
            .as_str()
            .is_some_and(|help| help.contains("rustup component add rustfmt")),
        "{fmt}"
    );
    assert_eq!(fmt["diagnostics"].as_array().map(Vec::len), Some(0));
    assert_eq!(
        fixture.tool_args(),
        ["clippy --version", CLIPPY, "fmt --version", TEST]
    );
}

// DES-0003 T-011
#[test]
fn missing_clippy_is_an_error() {
    let fixture = tools_fixture("");
    fixture.behave("case \"$*\" in \"clippy --version\") exit 101 ;; esac\n");

    let (code, report) = check_json(&fixture);
    assert_eq!(code, 1);
    let clippy = result(&report, "tool.clippy");
    assert_eq!(clippy["status"], "error", "{clippy}");
    assert!(
        clippy["error-help"]
            .as_str()
            .is_some_and(|help| help.contains("rustup component add clippy")),
        "{clippy}"
    );
    assert!(!fixture.tool_args().iter().any(|args| args == CLIPPY));
}

// DES-0003 T-013
#[test]
fn cargo_killed_by_a_signal_is_an_error() {
    let fixture = tools_fixture("");
    fixture.behave("case \"$*\" in \"test --workspace\") kill -9 $$ ;; esac\n");

    let (code, report) = check_json(&fixture);
    assert_eq!(code, 1);
    let test = result(&report, "tool.test");
    assert_eq!(test["status"], "error", "{test}");
    assert!(
        test["error"]
            .as_str()
            .is_some_and(|reason| reason.contains("terminated by a signal")),
        "{test}"
    );
}

// DES-0003 T-014 (end-to-end part) and T-015
#[test]
fn tool_output_appears_only_in_the_output_field() {
    let fixture = tools_fixture("");
    fixture.behave(
        r#"case "$*" in
  *--version) ;;
  *) printf 'fake stdout for %s\n' "$1"
     printf '\033[31mfake stderr\033[0m for %s\n' "$1" >&2
     exit 1 ;;
esac
"#,
    );

    let (code, report, stderr) = run_json(&mut fixture.foundry(&["check", "--format", "json"]));
    assert_eq!(code, 1);
    for (id, command, help, tool) in [
        ("tool.clippy", CLIPPY, CLIPPY_HELP, "clippy"),
        ("tool.fmt", FMT, FMT_HELP, "fmt"),
        ("tool.test", TEST, TEST_HELP, "test"),
    ] {
        let diagnostic = failure(&report, id);
        assert_tool_diagnostic(diagnostic, command, help);
        assert_eq!(
            diagnostic["message"],
            format!("`cargo {command}` exited with code 1")
        );
        assert_eq!(
            diagnostic["output"],
            format!("stdout:\nfake stdout for {tool}\n\nstderr:\nfake stderr for {tool}")
        );
    }
    assert!(!stderr.contains("fake"), "{stderr}");

    // Human output prints the tail under the diagnostic, not while the tool runs.
    let output = fixture.foundry(&["check"]).output().expect("run");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("fake"), "{stderr}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("    fake stdout for test"));
}

// DES-0003 T-016
#[test]
fn an_earlier_failure_does_not_stop_later_rules() {
    let fixture = tools_fixture("");
    fixture.behave(&format!("case \"$*\" in \"{CLIPPY}\") exit 1 ;; esac\n"));

    let (code, report) = check_json(&fixture);
    assert_eq!(code, 1);
    assert_eq!(fixture.tool_args(), ALL_CALLS);
    let expected = [
        ("tool.clippy", "failed"),
        ("tool.fmt", "passed"),
        ("tool.test", "passed"),
    ]
    .map(|(rule, status)| (rule.to_owned(), status.to_owned()));
    assert_eq!(statuses(&report), expected);
}

// DES-0003 T-017
#[test]
fn disabled_tool_rules_do_not_run() {
    let fixture = tools_fixture(
        "\"tool.clippy\" = \"allow\"\n\"tool.fmt\" = \"allow\"\n\"tool.test\" = \"allow\"\n",
    );

    let (code, report) = check_json(&fixture);
    assert_eq!(code, 0);
    assert_eq!(report["results"], Value::Array(Vec::new()));
    let disabled = report["disabled"].as_array().expect("disabled");
    for id in ["tool.clippy", "tool.fmt", "tool.test"] {
        assert!(disabled.contains(&Value::from(id)), "{report}");
    }
    assert_eq!(fixture.tool_calls(), []);
}

// DES-0003 T-018
#[test]
fn bad_rule_tables_are_config_errors() {
    for (rules, needle) in [
        (
            "\"tool.clippy\" = { level = \"deny\", args = \"--lib\" }\n",
            "args",
        ),
        ("\"tool.test\" = {}\n", "level"),
    ] {
        let fixture = tools_fixture(rules);
        let (code, report) = check_json(&fixture);
        assert_eq!(code, 2, "{rules}");
        assert_eq!(report["status"], "config-error");
        let errors = report["errors"].as_array().expect("errors");
        assert_eq!(errors.len(), 1, "{report}");
        let text = format!("{} {}", errors[0]["key"], errors[0]["message"]);
        assert!(text.contains(needle), "{rules}: {text}");
        assert_eq!(fixture.tool_calls(), []);
    }
}

// DES-0003 T-019
#[test]
fn exceptions_on_tool_rules_are_config_errors() {
    let fixture = Fixture::with_config(&format!(
        "{TOOLS_ONLY}\n[[exceptions]]\nrule = \"tool.test\"\npath = \"**\"\nreason = \"flaky\"\n"
    ));
    let (code, report) = check_json(&fixture);
    assert_eq!(code, 2);
    let message = report["errors"][0]["message"].as_str().expect("message");
    assert!(
        message.contains("tool.test") && message.contains("does not accept exceptions"),
        "{message}"
    );
    assert_eq!(fixture.tool_calls(), []);
}

// DES-0003 T-021
#[test]
fn human_format_prints_progress_lines_and_json_does_not() {
    let fixture = tools_fixture("");
    let output = fixture.foundry(&["check"]).output().expect("run");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let running: Vec<&str> = stderr
        .lines()
        .filter(|line| line.starts_with("Running "))
        .collect();
    assert_eq!(
        running,
        [
            "Running tool.clippy: cargo clippy --workspace --all-targets -- -D warnings",
            "Running tool.fmt: cargo fmt --all -- --check",
            "Running tool.test: cargo test --workspace",
        ]
    );
    assert!(!String::from_utf8_lossy(&output.stdout).contains("Running "));

    let (_, _, stderr) = run_json(&mut fixture.foundry(&["check", "--format", "json"]));
    assert!(!stderr.contains("Running"), "{stderr}");
}

// DES-0003 T-022
#[test]
fn large_output_does_not_deadlock() {
    let fixture = tools_fixture("");
    fixture.behave(
        r#"case "$*" in
  "test --workspace")
    yes 'a line of stderr output' | head -c 2097152 >&2
    echo 'the only stdout line'
    exit 1 ;;
esac
"#,
    );

    let (code, report, _) = run_json(
        fixture
            .foundry(&["check", "--format", "json"])
            .timeout(Duration::from_secs(120)),
    );
    assert_eq!(code, 1);
    let output = failure(&report, "tool.test")["output"]
        .as_str()
        .expect("output");
    let stderr = output
        .strip_prefix("stdout:\nthe only stdout line\n\nstderr:\n")
        .unwrap_or_else(|| panic!("unexpected output start: {:.200}", output));
    let lines: Vec<&str> = stderr.lines().collect();
    assert!(
        lines[0].starts_with("[... ") && lines[0].ends_with(" earlier lines omitted ...]"),
        "{}",
        lines[0]
    );
    assert_eq!(lines.len(), 41);
    assert!(
        lines[1..40]
            .iter()
            .all(|line| *line == "a line of stderr output")
    );
}

/// A fixture for the real cargo, with crate `a`'s `src/lib.rs` set to `lib`.
fn real_fixture(extra_rules: &str, lib: &str) -> Fixture {
    let fixture = tools_fixture(extra_rules);
    fixture.write("ws/crates/a/src/lib.rs", lib);
    fixture
}

/// `check --format json` with the real cargo.
fn real_check(fixture: &Fixture) -> (i32, Value) {
    let (code, report, _) = run_json(
        fixture
            .foundry(&["check", "--format", "json"])
            .env("CARGO", env!("CARGO")),
    );
    (code, report)
}

/// The contents of every file under `dir`, except under `target/`.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        for entry in fs::read_dir(&current).expect("read directory") {
            let path = entry.expect("directory entry").path();
            if path.is_dir() {
                if path != dir.join("target") {
                    pending.push(path);
                }
            } else {
                files.insert(path.clone(), fs::read(&path).expect("read file"));
            }
        }
    }
    files
}

// DES-0003 T-001 and T-020 (real cargo)
#[test]
fn unformatted_code_fails_and_no_file_changes() {
    let fixture = real_fixture("", "pub fn  f( ) -> u32 { 1 }\n");
    std::process::Command::new(env!("CARGO"))
        .arg("generate-lockfile")
        .current_dir(fixture.root())
        .status()
        .expect("generate Cargo.lock");
    assert!(fixture.root().join("Cargo.lock").is_file());
    let before = snapshot(&fixture.root());

    let (code, report) = real_check(&fixture);
    assert_eq!(code, 1, "{report}");
    let diagnostic = failure(&report, "tool.fmt");
    assert_tool_diagnostic(diagnostic, FMT, FMT_HELP);
    let output = diagnostic["output"].as_str().expect("output");
    assert!(output.contains("pub fn f() -> u32"), "{output}");
    assert_eq!(result(&report, "tool.clippy")["status"], "passed");
    assert_eq!(result(&report, "tool.test")["status"], "passed");

    assert_eq!(snapshot(&fixture.root()), before);
}

// DES-0003 T-005 (real cargo)
#[test]
fn a_clean_workspace_passes() {
    let fixture = real_fixture(
        "",
        "pub fn one() -> u32 {\n    1\n}\n\n#[test]\nfn one_is_one() {\n    assert_eq!(one(), 1);\n}\n",
    );
    let (code, report) = real_check(&fixture);
    assert_eq!(code, 0, "{report}");
    let expected =
        ["tool.clippy", "tool.fmt", "tool.test"].map(|rule| (rule.to_owned(), "passed".to_owned()));
    assert_eq!(statuses(&report), expected);
}

// DES-0003 T-006 and T-009 (real cargo)
#[test]
fn a_clippy_warning_fails_and_warn_level_still_passes() {
    let rules = "\"tool.fmt\" = \"allow\"\n\"tool.test\" = \"allow\"\n";
    let lib = "pub fn f() {\n    let unused = 1;\n}\n";
    let fixture = real_fixture(rules, lib);

    let (code, report) = real_check(&fixture);
    assert_eq!(code, 1, "{report}");
    let diagnostic = failure(&report, "tool.clippy");
    assert_tool_diagnostic(diagnostic, CLIPPY, CLIPPY_HELP);
    assert_eq!(diagnostic["level"], "deny");
    let output = diagnostic["output"].as_str().expect("output");
    assert!(output.contains("unused variable"), "{output}");

    fixture.write(
        "ws/foundry.toml",
        &format!("{TOOLS_ONLY}{rules}\"tool.clippy\" = \"warn\"\n"),
    );
    let (code, report) = real_check(&fixture);
    assert_eq!(code, 0, "{report}");
    assert_eq!(failure(&report, "tool.clippy")["level"], "warn");
}

// DES-0003 T-007 (real cargo)
#[test]
fn a_failing_test_fails() {
    let fixture = real_fixture(
        "\"tool.clippy\" = \"allow\"\n\"tool.fmt\" = \"allow\"\n",
        "#[test]\nfn fails_on_purpose() {\n    assert_eq!(1 + 1, 3);\n}\n",
    );
    let (code, report) = real_check(&fixture);
    assert_eq!(code, 1, "{report}");
    let diagnostic = failure(&report, "tool.test");
    assert_tool_diagnostic(diagnostic, TEST, TEST_HELP);
    let output = diagnostic["output"].as_str().expect("output");
    assert!(output.contains("fails_on_purpose"), "{output}");
}

// DES-0003 T-008 (real cargo)
#[test]
fn a_compile_error_is_failed_not_error() {
    let fixture = real_fixture(
        "\"tool.fmt\" = \"allow\"\n",
        "pub fn f() -> u32 {\n    \"not a number\"\n}\n",
    );
    let (code, report) = real_check(&fixture);
    assert_eq!(code, 1, "{report}");
    failure(&report, "tool.clippy");
    failure(&report, "tool.test");
}
