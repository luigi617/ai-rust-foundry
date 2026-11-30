//! End-to-end tests of `integrity.policy-weakening` (DES-0004 section 5).
//!
//! Each test commits a base `foundry.toml` in a temporary git repository, stores it at
//! `refs/remotes/origin/main`, edits the working tree and runs `check`. The tool rules
//! run against the Cargo shim, which passes them. Tests that inspect git calls put a git
//! shim first on `PATH` that logs each call and then runs the real git.

#![cfg(unix)]

mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::{Value, json};
use support::{Fixture, json_document};

/// The base policy. `"tool.clippy"` is on line 6 (T-019).
const POLICY: &str = r#"schema-version = 1

[rules]
"arch.crate-dependency" = "allow"
"integrity.policy-weakening" = { level = "deny", base = "origin/main" }
"tool.clippy" = "deny"
"tool.fmt" = "deny"
"tool.test" = "deny"
"#;

/// A policy in which only this rule runs.
const ONLY_INTEGRITY: &str = r#"schema-version = 1

[rules]
"arch.crate-dependency" = "allow"
"integrity.policy-weakening" = { level = "deny", base = "origin/main" }
"tool.clippy" = "allow"
"tool.fmt" = "allow"
"tool.test" = "allow"
"#;

const RULE: &str = "integrity.policy-weakening";
const INTRODUCED: &str = "policy introduced; no base version to compare";
const APPROVAL: &str = "If this change is intentional, put it in its own pull request for \
                        review by the owners of foundry.toml.";
const FORBIDDEN: [&str; 7] = [
    "fetch",
    "pull",
    "push",
    "ls-remote",
    "remote",
    "clone",
    "submodule",
];

/// A fixture whose committed base policy is `base`.
fn based_on(base: &str) -> Fixture {
    let fixture = Fixture::with_config(base);
    fixture.commit_base();
    fixture
}

/// A fixture with base policy `base` and `current` in the working tree.
fn changed(base: &str, current: &str) -> Fixture {
    let fixture = based_on(base);
    fixture.write("ws/foundry.toml", current);
    fixture
}

/// Runs `cmd` and returns the exit code and the parsed JSON report.
fn run_json(cmd: &mut Command) -> (i32, Value) {
    let output = cmd.output().expect("run cargo-foundry");
    let code = output.status.code().expect("exit code");
    (code, json_document(&output.stdout))
}

/// Runs `check --format json` and returns the exit code and this rule's result.
fn check(fixture: &Fixture) -> (i32, Value) {
    let (code, report) = run_json(&mut fixture.foundry(&["check", "--format", "json"]));
    (code, rule_result(&report))
}

fn rule_result(report: &Value) -> Value {
    report["results"]
        .as_array()
        .and_then(|results| results.iter().find(|r| r["rule"] == RULE))
        .unwrap_or_else(|| panic!("no result for {RULE}: {report}"))
        .clone()
}

fn messages(result: &Value) -> Vec<&str> {
    result["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .map(|d| d["message"].as_str().expect("message"))
        .collect()
}

/// Asserts a passed result with no diagnostics and no notes, and exit 0.
fn assert_passed(fixture: &Fixture) {
    let (code, result) = check(fixture);
    assert_eq!(result["status"], "passed", "{result}");
    assert_eq!(result["diagnostics"], json!([]));
    assert_eq!(result["notes"], json!([]));
    assert_eq!(code, 0);
}

/// Asserts a failed result, exit 1, and returns it.
fn assert_failed(fixture: &Fixture) -> Value {
    let (code, result) = check(fixture);
    assert_eq!(result["status"], "failed", "{result}");
    assert_eq!(code, 1);
    result
}

/// Asserts an error result with no diagnostics, exit 1, and returns it.
fn assert_error(fixture: &Fixture) -> Value {
    let (code, result) = check(fixture);
    assert_eq!(result["status"], "error", "{result}");
    assert!(result["error"].as_str().is_some_and(|e| !e.is_empty()));
    assert_eq!(result["diagnostics"], json!([]));
    assert_eq!(code, 1);
    result
}

fn error_help(result: &Value) -> &str {
    result["error-help"].as_str().unwrap_or_default()
}

/// The 1-based line of the first line of `source` that equals `line`.
fn line_of(source: &str, line: &str) -> u64 {
    let index = source
        .lines()
        .position(|l| l == line)
        .unwrap_or_else(|| panic!("{line:?} not in {source}"));
    u64::try_from(index + 1).expect("small line number")
}

fn with_body(body: &str) -> String {
    format!("{POLICY}{body}")
}

/// A git shim on `PATH` that logs every call and then runs the real git.
struct GitShim {
    dir: PathBuf,
    log: PathBuf,
}

const GIT_SHIM: &str = r#"#!/bin/sh
printf '%s|%s|%s\n' "${GIT_TERMINAL_PROMPT-<unset>}" "${GIT_NO_LAZY_FETCH-<unset>}" "$*" >> "$GIT_SHIM_LOG"
if [ "$1" = version ] && [ -n "$FAKE_GIT_VERSION" ]; then
  echo "git version $FAKE_GIT_VERSION"
  exit 0
fi
exec "$REAL_GIT" "$@"
"#;

impl GitShim {
    fn new(fixture: &Fixture) -> Self {
        let dir = fixture.path("gitbin");
        fixture.write("gitbin/git", GIT_SHIM);
        fs::set_permissions(dir.join("git"), fs::Permissions::from_mode(0o755))
            .expect("chmod git shim");
        Self {
            dir,
            log: fixture.path("git.log"),
        }
    }

    /// Puts the shim first on `PATH` for `cmd`.
    fn install(&self, cmd: &mut Command) {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut dirs = vec![self.dir.clone()];
        dirs.extend(std::env::split_paths(&path));
        cmd.env("PATH", std::env::join_paths(dirs).expect("PATH"))
            .env("REAL_GIT", real_git())
            .env("GIT_SHIM_LOG", &self.log);
    }

    /// Each call as `(GIT_TERMINAL_PROMPT, GIT_NO_LAZY_FETCH, arguments)`.
    fn calls(&self) -> Vec<(String, String, String)> {
        fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(|line| {
                let mut fields = line.splitn(3, '|').map(str::to_owned);
                let mut next = || fields.next().expect("log field");
                (next(), next(), next())
            })
            .collect()
    }

    /// The git subcommand of each call.
    fn subcommands(&self) -> Vec<String> {
        self.calls()
            .into_iter()
            .map(|(_, _, args)| args.split(' ').next().unwrap_or_default().to_owned())
            .collect()
    }
}

/// The real git on `PATH`.
fn real_git() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|dir| dir.join("git"))
        .find(|git| git.is_file())
        .expect("git on PATH")
}

/// A blob-less partial clone of the fixture's committed workspace, at `clone/`, with
/// the workspace files written untracked and an unreachable `origin`. Returns its path.
fn partial_clone(fixture: &Fixture) -> PathBuf {
    fixture.commit_base();
    fixture.git("ws", &["config", "uploadpack.allowFilter", "true"]);
    let source = format!("file://{}", fixture.root().display());
    let clone = fixture.path("clone");
    fixture.git(
        "",
        &[
            "clone",
            "-q",
            "--filter=blob:none",
            "--no-checkout",
            &source,
            "clone",
        ],
    );
    fixture.git(
        "clone",
        &["remote", "set-url", "origin", "file:///nonexistent/foundry"],
    );
    for file in [
        "Cargo.toml",
        "foundry.toml",
        "crates/a/Cargo.toml",
        "crates/a/src/lib.rs",
    ] {
        let text = fs::read_to_string(fixture.root().join(file)).expect("workspace file");
        fixture.write(&format!("clone/{file}"), &text);
    }
    clone
}

/// Whether the object `oid` is present in the repository at `dir`, without fetching.
fn has_object(dir: &Path, oid: &str) -> bool {
    std::process::Command::new("git")
        .args(["cat-file", "-e", oid])
        .current_dir(dir)
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("run git")
        .status
        .success()
}

// DES-0004 T-001
#[test]
fn an_unchanged_policy_passes() {
    assert_passed(&based_on(POLICY));
}

// DES-0004 T-002
#[test]
fn a_workspace_in_a_subfolder_is_compared_at_its_own_path() {
    let fixture = Fixture::with_config(POLICY);
    fixture.commit_base_in("");
    fixture.write(
        "ws/foundry.toml",
        &POLICY.replace(r#""tool.fmt" = "deny""#, r#""tool.fmt" = "warn""#),
    );
    let result = assert_failed(&fixture);
    assert_eq!(
        messages(&result),
        [r#"rule "tool.fmt" lowered from deny to warn"#]
    );
}

// DES-0004 T-003
#[test]
fn a_missing_object_in_a_partial_clone_is_an_error_without_network_or_prompts() {
    let fixture = Fixture::with_config(ONLY_INTEGRITY);
    let clone = partial_clone(&fixture);
    let oid = fixture.git("ws", &["rev-parse", "HEAD:foundry.toml"]);
    assert!(
        !has_object(&clone, oid.trim()),
        "the base blob must be missing"
    );
    let shim = GitShim::new(&fixture);

    let mut cmd = fixture.foundry(&["check", "--format", "json"]);
    cmd.current_dir(&clone).timeout(Duration::from_secs(30));
    shim.install(&mut cmd);
    let (code, report) = run_json(&mut cmd);
    let result = rule_result(&report);
    assert_eq!(result["status"], "error", "{result}");
    assert_eq!(code, 1);

    let calls = shim.calls();
    assert!(!calls.is_empty());
    for (prompt, lazy, args) in &calls {
        assert_eq!((prompt.as_str(), lazy.as_str()), ("0", "1"), "{args}");
    }
    let subcommands = shim.subcommands();
    assert!(
        subcommands.contains(&"cat-file".to_owned()),
        "{subcommands:?}"
    );
    for subcommand in &subcommands {
        assert!(!FORBIDDEN.contains(&subcommand.as_str()), "{subcommands:?}");
    }
}

// DES-0004 T-004 (a)
#[test]
fn old_git_in_a_partial_clone_is_an_error_before_reading_objects() {
    let fixture = Fixture::with_config(ONLY_INTEGRITY);
    let clone = partial_clone(&fixture);
    let shim = GitShim::new(&fixture);

    let mut cmd = fixture.foundry(&["check", "--format", "json"]);
    cmd.current_dir(&clone).env("FAKE_GIT_VERSION", "2.39.0");
    shim.install(&mut cmd);
    let (code, report) = run_json(&mut cmd);
    let result = rule_result(&report);
    assert_eq!(result["status"], "error", "{result}");
    assert_eq!(code, 1);
    assert!(error_help(&result).contains("Upgrade git"), "{result}");
    let subcommands = shim.subcommands();
    assert!(
        subcommands.contains(&"version".to_owned()),
        "{subcommands:?}"
    );
    for subcommand in ["ls-tree", "cat-file"] {
        assert!(
            !subcommands.contains(&subcommand.to_owned()),
            "{subcommands:?}"
        );
    }
}

// DES-0004 T-004 (b)
#[test]
fn old_git_in_a_full_clone_passes() {
    let fixture = based_on(ONLY_INTEGRITY);
    let shim = GitShim::new(&fixture);
    let mut cmd = fixture.foundry(&["check", "--format", "json"]);
    cmd.env("FAKE_GIT_VERSION", "2.39.0");
    shim.install(&mut cmd);
    let (code, report) = run_json(&mut cmd);
    assert_eq!(rule_result(&report)["status"], "passed", "{report}");
    assert_eq!(code, 0);
    assert!(shim.subcommands().contains(&"cat-file".to_owned()));
}

// DES-0004 T-005
#[test]
fn the_repository_is_not_changed() {
    let fixture = based_on(POLICY);
    let staged = POLICY.replace(r#""tool.fmt" = "deny""#, r#""tool.fmt" = "warn""#);
    fixture.write("ws/foundry.toml", &staged);
    fixture.git("ws", &["add", "foundry.toml"]);
    fixture.write(
        "ws/foundry.toml",
        &staged.replace(r#""tool.test" = "deny""#, r#""tool.test" = "warn""#),
    );
    fixture.write("ws/notes.txt", "untracked\n");
    let snapshot = || {
        [
            vec!["status", "--porcelain"],
            vec!["ls-files", "--stage"],
            vec!["for-each-ref"],
            vec!["stash", "list"],
            vec!["symbolic-ref", "HEAD"],
        ]
        .map(|args| fixture.git("ws", &args))
    };
    let before = snapshot();
    let index = fs::read(fixture.path("ws/.git/index")).expect("index");

    assert_failed(&fixture);

    assert_eq!(snapshot(), before);
    assert_eq!(
        fs::read(fixture.path("ws/.git/index")).expect("index"),
        index
    );
}

// DES-0004 T-006
#[test]
fn uncommitted_edits_are_checked() {
    let fixture = based_on(POLICY);
    fixture.write(
        "ws/foundry.toml",
        &POLICY.replace(r#""tool.test" = "deny""#, r#""tool.test" = "allow""#),
    );
    let result = assert_failed(&fixture);
    assert_eq!(
        messages(&result),
        [r#"rule "tool.test" lowered from deny to allow"#]
    );
}

/// Runs `check` and asserts a config error on `rules."integrity.policy-weakening".base`.
fn assert_base_config_error(fixture: &Fixture) -> Value {
    let (code, report) = run_json(&mut fixture.foundry(&["check", "--format", "json"]));
    assert_eq!(code, 2, "{report}");
    assert_eq!(report["status"], "config-error");
    let errors = report["errors"].as_array().expect("errors");
    assert!(
        errors
            .iter()
            .any(|e| e["key"] == r#"rules."integrity.policy-weakening".base"#),
        "{report}"
    );
    report
}

// DES-0004 T-007
#[test]
fn a_missing_base_is_a_config_error() {
    let policy = ONLY_INTEGRITY.replace(r#"{ level = "deny", base = "origin/main" }"#, r#""deny""#);
    assert_base_config_error(&based_on(&policy));
}

// DES-0004 T-008
#[test]
fn leaving_the_rule_out_is_a_config_error() {
    let policy = ONLY_INTEGRITY.replace(
        "\"integrity.policy-weakening\" = { level = \"deny\", base = \"origin/main\" }\n",
        "",
    );
    let report = assert_base_config_error(&based_on(&policy));
    let help = report["errors"][0]["help"].as_str().expect("help");
    assert!(
        help.contains("add `base`") && help.contains(r#""allow""#),
        "{help}"
    );
}

// DES-0004 T-009
#[test]
fn a_bad_base_is_a_config_error() {
    let fixture = Fixture::new();
    let target = fixture.path("x");
    for base in [format!("--output={}", target.display()), String::new()] {
        let policy = ONLY_INTEGRITY.replace(r#"base = "origin/main""#, &format!("base = {base:?}"));
        fixture.write("ws/foundry.toml", &policy);
        assert_base_config_error(&fixture);
    }
    assert!(!target.exists());
}

// DES-0004 T-010
#[test]
fn a_disabled_rule_needs_no_valid_base() {
    for entry in [r#""allow""#, r#"{ level = "allow", base = "" }"#] {
        let policy = ONLY_INTEGRITY.replace(r#"{ level = "deny", base = "origin/main" }"#, entry);
        let fixture = Fixture::with_config(&policy);
        let (code, report) = run_json(&mut fixture.foundry(&["check", "--format", "json"]));
        assert_eq!(code, 0, "{report}");
        assert_eq!(report["results"], json!([]));
        assert!(
            report["disabled"]
                .as_array()
                .is_some_and(|ids| ids.contains(&json!(RULE)))
        );
    }
}

// DES-0004 T-011
#[test]
fn an_exception_for_this_rule_is_a_config_error() {
    let exception = "\n[[exceptions]]\nrule = \"integrity.policy-weakening\"\n\
                     path = \"foundry.toml\"\nreason = \"r\"\n";
    let fixture = based_on(&format!("{ONLY_INTEGRITY}{exception}"));
    let (code, report) = run_json(&mut fixture.foundry(&["check", "--format", "json"]));
    assert_eq!(code, 2, "{report}");
    assert_eq!(report["errors"][0]["key"], "exceptions[0].rule");
}

// DES-0004 T-012
#[test]
fn missing_git_is_an_error() {
    let fixture = based_on(ONLY_INTEGRITY);
    let (code, report) = run_json(
        fixture
            .foundry(&["check", "--format", "json"])
            .env("PATH", fixture.path("elsewhere")),
    );
    let result = rule_result(&report);
    assert_eq!(result["status"], "error", "{result}");
    assert!(error_help(&result).contains("Install git"), "{result}");
    assert_eq!(code, 1);
}

// DES-0004 T-013
#[test]
fn a_workspace_outside_a_git_work_tree_is_an_error() {
    let fixture = Fixture::with_config(ONLY_INTEGRITY);
    let mut cmd = fixture.foundry(&["check", "--format", "json"]);
    cmd.env("GIT_CEILING_DIRECTORIES", fixture.path(""));
    let (code, report) = run_json(&mut cmd);
    let result = rule_result(&report);
    assert_eq!(result["status"], "error", "{result}");
    assert!(
        result["error"]
            .as_str()
            .is_some_and(|e| e.contains("not in a git work tree")),
        "{result}"
    );
    assert_eq!(code, 1);
}

// DES-0004 T-014
#[test]
fn a_missing_base_ref_is_an_error_with_fetch_help() {
    let fixture = Fixture::with_config(ONLY_INTEGRITY);
    fixture.git("ws", &["init", "-q", "-b", "main"]);
    fixture.git("ws", &["add", "-A"]);
    fixture.git("ws", &["commit", "-q", "-m", "base"]);
    let result = assert_error(&fixture);
    let help = error_help(&result);
    assert!(
        help.contains("git fetch") && help.contains("fetch-depth: 0"),
        "{result}"
    );
}

// DES-0004 T-015
#[test]
fn a_new_policy_passes_with_a_note() {
    let fixture = Fixture::new();
    fixture.commit_base();
    fixture.write("ws/foundry.toml", ONLY_INTEGRITY);

    let (code, result) = check(&fixture);
    assert_eq!(result["status"], "passed", "{result}");
    assert_eq!(result["notes"], json!([INTRODUCED]));
    assert_eq!(code, 0);
    fixture
        .foundry(&["check"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains(format!("  note: {INTRODUCED}\n")));
}

// DES-0004 T-016
#[test]
fn a_missing_base_object_is_an_error() {
    let fixture = based_on(ONLY_INTEGRITY);
    let oid = fixture.git("ws", &["rev-parse", "origin/main:foundry.toml"]);
    let oid = oid.trim();
    let object = fixture.path(&format!("ws/.git/objects/{}/{}", &oid[..2], &oid[2..]));
    fs::remove_file(object).expect("delete the loose object");
    assert_error(&fixture);
}

// DES-0004 T-017 (a)
#[test]
fn a_symlink_at_base_is_an_error() {
    let fixture = Fixture::with_config(ONLY_INTEGRITY);
    let link = fixture.path("ws/foundry.toml");
    fs::rename(&link, fixture.path("ws/policy.toml")).expect("move policy");
    std::os::unix::fs::symlink("policy.toml", &link).expect("symlink");
    fixture.commit_base();
    fs::remove_file(&link).expect("remove symlink");
    fixture.write("ws/foundry.toml", ONLY_INTEGRITY);

    let result = assert_error(&fixture);
    assert!(
        result["error"]
            .as_str()
            .is_some_and(|e| e.contains("symbolic link")),
        "{result}"
    );
}

// DES-0004 T-017 (b)
#[test]
fn a_directory_at_base_is_an_error() {
    let fixture = Fixture::new();
    fixture.write("ws/foundry.toml/inner.toml", ONLY_INTEGRITY);
    fixture.commit_base();
    fs::remove_dir_all(fixture.path("ws/foundry.toml")).expect("remove directory");
    fixture.write("ws/foundry.toml", ONLY_INTEGRITY);

    let result = assert_error(&fixture);
    assert!(
        result["error"]
            .as_str()
            .is_some_and(|e| e.contains("directory")),
        "{result}"
    );
}

// DES-0004 T-018
#[test]
fn a_broken_base_file_is_an_error() {
    for base in [
        "schema-version = [\n".to_owned(),
        format!("colour = true\n{ONLY_INTEGRITY}"),
        ONLY_INTEGRITY.replace("schema-version = 1", "schema-version = 99"),
    ] {
        let fixture = changed(&base, ONLY_INTEGRITY);
        let result = assert_error(&fixture);
        let commit = fixture.git("ws", &["rev-parse", "HEAD"]);
        let reason = result["error"].as_str().expect("reason");
        assert!(reason.contains(commit.trim()), "{reason}");
        assert!(reason.contains("is not a valid policy"), "{reason}");
    }
}

// DES-0004 T-019
#[test]
fn a_lowered_level_is_reported_at_its_line() {
    assert_eq!(line_of(POLICY, r#""tool.clippy" = "deny""#), 6);
    let current = POLICY.replace(r#""tool.clippy" = "deny""#, r#""tool.clippy" = "warn""#);
    let fixture = changed(POLICY, &current);

    let result = assert_failed(&fixture);
    let help = format!(
        "Restore \"tool.clippy\" = \"deny\" and fix the findings of \"tool.clippy\". {APPROVAL}"
    );
    assert_eq!(
        result["diagnostics"],
        json!([{
            "rule": RULE,
            "level": "deny",
            "message": "rule \"tool.clippy\" lowered from deny to warn",
            "location": { "file": "foundry.toml", "line": 6 },
            "help": help,
            "output": null,
            "excepted": null,
        }])
    );
    fixture
        .foundry(&["check"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains(
            "  deny: rule \"tool.clippy\" lowered from deny to warn\n    --> foundry.toml:6\n",
        ))
        .stdout(predicate::str::contains(format!("    help: {help}\n")));
}

// DES-0004 T-020
#[test]
fn removing_a_default_deny_entry_passes() {
    let current = POLICY.replace("\"tool.fmt\" = \"deny\"\n", "");
    assert_passed(&changed(POLICY, &current));
}

const BOUNDARY: &str = "\n[[architecture.boundaries]]\nfrom = \"core\"\ndeny = [\"infra\"]\n";

// DES-0004 T-022
#[test]
fn a_removed_boundary_is_reported_without_a_line() {
    let result = assert_failed(&changed(&with_body(BOUNDARY), POLICY));
    assert_eq!(
        messages(&result),
        [r#"boundary "core" no longer denies "infra""#]
    );
    assert_eq!(
        result["diagnostics"][0]["location"],
        json!({ "file": "foundry.toml", "line": null })
    );
    let help = result["diagnostics"][0]["help"].as_str().expect("help");
    assert!(help.starts_with("Restore the boundary and remove the dependency instead."));
}

// DES-0004 T-023
#[test]
fn a_rewritten_deny_entry_is_reported() {
    let base = BOUNDARY.replace(r#"["infra"]"#, r#"["infra", "api-*"]"#);
    let current = BOUNDARY.replace(r#"["infra"]"#, r#"["infra", "api-v1"]"#);
    let result = assert_failed(&changed(&with_body(&base), &with_body(&current)));
    assert_eq!(
        messages(&result),
        [r#"boundary "core" no longer denies "api-*""#]
    );
}

// DES-0004 T-024
#[test]
fn turning_include_dev_off_is_reported_at_the_boundary_header() {
    let base = with_body(&format!("{BOUNDARY}include-dev = true\n"));
    for current in [
        with_body(&format!("{BOUNDARY}include-dev = false\n")),
        with_body(BOUNDARY),
    ] {
        let result = assert_failed(&changed(&base, &current));
        assert_eq!(
            messages(&result),
            [r#"boundary "core" -> "infra" no longer checks dev-dependencies"#]
        );
        let header = line_of(&current, "[[architecture.boundaries]]");
        assert_eq!(result["diagnostics"][0]["location"]["line"], header);
    }
}

// DES-0004 T-025
#[test]
fn removing_a_boundary_with_include_dev_reports_only_removed_pairs() {
    let base = BOUNDARY.replace(r#"["infra"]"#, r#"["infra", "api"]"#);
    let base = with_body(&format!("{base}include-dev = true\n"));
    let result = assert_failed(&changed(&base, POLICY));
    assert_eq!(
        messages(&result),
        [
            r#"boundary "core" no longer denies "api""#,
            r#"boundary "core" no longer denies "infra""#,
        ]
    );
}

fn exception(path: &str, reason: &str) -> String {
    format!(
        "\n[[exceptions]]\nrule = \"arch.crate-dependency\"\npath = \"{path}\"\nreason = \"{reason}\"\n"
    )
}

// DES-0004 T-026
#[test]
fn a_new_exception_is_reported_at_its_header() {
    let current = with_body(&exception("crates/legacy/**", "Tracked in #12"));
    let result = assert_failed(&changed(POLICY, &current));
    assert_eq!(
        messages(&result),
        [r#"new exception for "arch.crate-dependency" on "crates/legacy/**": Tracked in #12"#]
    );
    let header = line_of(&current, "[[exceptions]]");
    assert_eq!(result["diagnostics"][0]["location"]["line"], header);
    let help = result["diagnostics"][0]["help"].as_str().expect("help");
    assert_eq!(
        help,
        format!("Remove the exception and fix the code. {APPROVAL}")
    );
}

// DES-0004 T-027
#[test]
fn a_widened_exception_is_reported() {
    let base = with_body(&exception("crates/legacy/**", "r"));
    let current = with_body(&exception("crates/**", "r"));
    let result = assert_failed(&changed(&base, &current));
    assert_eq!(
        messages(&result),
        [r#"new exception for "arch.crate-dependency" on "crates/**": r"#]
    );
}

// DES-0004 T-029
#[test]
fn stricter_changes_pass() {
    let base = POLICY.replace(r#""tool.fmt" = "deny""#, r#""tool.fmt" = "warn""#);
    let base = format!("{base}{BOUNDARY}{}", exception("crates/old/**", "r"));
    let current = format!(
        "{POLICY}{}include-dev = true\n\n[[architecture.boundaries]]\nfrom = \"api\"\n\
         deny = [\"db\"]\n",
        BOUNDARY.replace(r#"["infra"]"#, r#"["infra", "db"]"#)
    );
    assert_passed(&changed(&base, &current));
}

// DES-0004 T-030
#[test]
fn neutral_changes_pass() {
    let base = format!(
        "{POLICY}{BOUNDARY}{}",
        exception("crates/old/**", "Old reason")
    );
    let current = r#"# The project's policy.

schema-version = 1

[[exceptions]]
reason = "New reason"
path = "crates/old/**"
rule = "arch.crate-dependency"

[rules]
"tool.test" = { level = "deny" }
"tool.fmt" = "deny"     # formatting
"tool.clippy" = "deny"
"integrity.policy-weakening" = { base = "origin/main", level = "deny" }
"arch.crate-dependency" = "allow"

[[architecture.boundaries]]
deny = ["infra"]
from = "core"
"#;
    assert_passed(&changed(&base, current));
}

// DES-0004 T-031
#[test]
fn patterns_and_paths_are_compared_as_text() {
    let current = BOUNDARY.replace(r#"from = "core""#, r#"from = "*""#);
    let result = assert_failed(&changed(&with_body(BOUNDARY), &with_body(&current)));
    assert_eq!(
        messages(&result),
        [r#"boundary "core" no longer denies "infra""#]
    );

    let base = with_body(&exception("crates/**", "r"));
    let current = with_body(&exception("crates/legacy/**", "r"));
    let result = assert_failed(&changed(&base, &current));
    assert_eq!(
        messages(&result),
        [r#"new exception for "arch.crate-dependency" on "crates/legacy/**": r"#]
    );
}

// DES-0004 T-032
#[test]
fn lowering_this_rule_keeps_its_base_level() {
    let current = POLICY.replace(
        r#"{ level = "deny", base = "origin/main" }"#,
        r#"{ level = "warn", base = "origin/main" }"#,
    );
    let fixture = changed(POLICY, &current);
    let (code, report) = run_json(&mut fixture.foundry(&["check", "--format", "json"]));
    let result = rule_result(&report);
    assert_eq!(result["status"], "failed", "{result}");
    assert_eq!(result["level"], "deny");
    assert_eq!(
        messages(&result),
        [r#"rule "integrity.policy-weakening" lowered from deny to warn"#]
    );
    assert_eq!(result["diagnostics"][0]["level"], "deny");
    assert_eq!(report["status"], "failed");
    assert_eq!(code, 1);
}

// DES-0004 T-033
#[test]
fn weakenings_are_reported_in_a_stable_order() {
    let base = format!(
        "{POLICY}{}include-dev = true\n\n[[architecture.boundaries]]\nfrom = \"api\"\n\
         deny = [\"db\"]\n",
        BOUNDARY
    );
    let current = format!(
        "{}{BOUNDARY}{}{}",
        POLICY
            .replace(r#""tool.test" = "deny""#, r#""tool.test" = "warn""#)
            .replace(r#""tool.fmt" = "deny""#, r#""tool.fmt" = "warn""#),
        exception("crates/b/**", "r"),
        exception("crates/a/**", "r"),
    );
    let fixture = changed(&base, &current);
    let run = || {
        fixture
            .foundry(&["check", "--format", "json"])
            .output()
            .expect("run cargo-foundry")
            .stdout
    };
    let first = run();
    assert_eq!(run(), first);
    let result = rule_result(&json_document(&first));
    assert_eq!(
        messages(&result),
        [
            r#"rule "tool.fmt" lowered from deny to warn"#,
            r#"rule "tool.test" lowered from deny to warn"#,
            r#"boundary "api" no longer denies "db""#,
            r#"boundary "core" -> "infra" no longer checks dev-dependencies"#,
            r#"new exception for "arch.crate-dependency" on "crates/a/**": r"#,
            r#"new exception for "arch.crate-dependency" on "crates/b/**": r"#,
        ]
    );
}

// DES-0004 T-035
#[test]
fn a_disabled_rule_shows_its_notice() {
    let policy =
        ONLY_INTEGRITY.replace(r#"{ level = "deny", base = "origin/main" }"#, r#""allow""#);
    let fixture = Fixture::with_config(&policy);
    let notice = "integrity.policy-weakening is disabled: policy changes are not checked";
    let (code, report) = run_json(&mut fixture.foundry(&["check", "--format", "json"]));
    assert_eq!(code, 0);
    assert_eq!(report["disabled-notes"], json!([notice]));
    fixture.foundry(&["check"]).assert().code(0).stdout(
        predicate::str::is_match(format!(r"(?m)^disabled: .*\n  note: {notice}$")).expect("regex"),
    );
}

/// Runs `init` with the git shim on `PATH`, asserts that it ran no git and printed
/// nothing about `base`, and returns the file it wrote (DES-0004 R-028).
fn init_without_git(fixture: &Fixture) -> String {
    let shim = GitShim::new(fixture);
    let mut cmd = fixture.foundry(&["init"]);
    shim.install(&mut cmd);
    let output = cmd.output().expect("run init");
    assert_eq!(output.status.code(), Some(0));
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!printed.contains("base"), "{printed}");
    assert_eq!(shim.calls(), []);
    let written = fs::read_to_string(fixture.root().join("foundry.toml")).expect("created");
    assert!(
        written.contains(
            "# Set `base` to the branch that changes are merged into.\n\
             \"integrity.policy-weakening\" = { level = \"deny\", base = \"origin/main\" }\n"
        ),
        "{written}"
    );
    written
}

// DES-0004 T-034 (a)
#[test]
fn init_writes_origin_main_even_when_origin_head_differs() {
    let fixture = Fixture::new();
    fixture.commit_base();
    fixture.git("ws", &["update-ref", "refs/remotes/origin/trunk", "HEAD"]);
    fixture.git(
        "ws",
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/trunk",
        ],
    );

    init_without_git(&fixture);

    let (code, result) = check(&fixture);
    assert_eq!(result["status"], "passed", "{result}");
    assert_eq!(result["notes"], json!([INTRODUCED]));
    assert_eq!(code, 0);
}

// DES-0004 T-034 (b)
#[test]
fn init_in_a_repository_without_a_remote_gives_an_error_with_fetch_help() {
    let fixture = Fixture::new();
    fixture.git("ws", &["init", "-q", "-b", "main"]);
    fixture.git("ws", &["add", "-A"]);
    fixture.git("ws", &["commit", "-q", "-m", "base"]);

    init_without_git(&fixture);

    let result = assert_error(&fixture);
    assert!(error_help(&result).contains("git fetch"), "{result}");
}
