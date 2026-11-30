//! End-to-end tests of `arch.crate-dependency` (DES-0002 section 5).
//!
//! Each test builds a Cargo workspace in a temporary directory and runs
//! `cargo foundry check --format json` with only `arch.crate-dependency` enabled. Unless
//! a test says otherwise, `$CARGO` is the fixture's logging shim, which passes
//! `locate-project` and `metadata` to the real Cargo.

#![cfg(unix)]

mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt as _;

use assert_cmd::Command;
use serde_json::{Value, json};
use support::{Fixture, json_document};

/// The config head: every other rule disabled.
const HEAD: &str = r#"schema-version = 1

[rules]
"integrity.policy-weakening" = "allow"
"tool.clippy" = "allow"
"tool.fmt" = "allow"
"tool.test" = "allow"
"#;

/// The boundary of the violation fixture.
const DOMAIN_DENIES_INFRA: &str = r#"
[[architecture.boundaries]]
from = "my-domain"
deny = ["my-infra"]
"#;

/// The help of the violation fixture's diagnostic.
const VIOLATION_HELP: &str = "Remove `my-infra` from [dependencies] in \
    crates/my-domain/Cargo.toml, or move the code that needs `my-infra` to a crate that \
    boundary #1 allows. Changing the boundary or adding an exception is a policy change and \
    needs its own review.";

/// A workspace whose `foundry.toml` is `HEAD` followed by `rest`.
fn fixture(rest: &str) -> Fixture {
    Fixture::with_config(&format!("{HEAD}{rest}"))
}

/// Writes the member crate `crates/<name>`. Its manifest has a six-line `[package]`
/// section, so the first line of `body` is line 7.
fn member(fixture: &Fixture, name: &str, body: &str) {
    fixture.write(
        &format!("ws/crates/{name}/Cargo.toml"),
        &format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
             publish = false\n\n{body}"
        ),
    );
    fixture.write(&format!("ws/crates/{name}/src/lib.rs"), "");
}

/// Writes leaf member crates with no dependencies.
fn leaves(fixture: &Fixture, names: &[&str]) {
    for name in names {
        member(fixture, name, "");
    }
}

/// The violation fixture: `my-domain` depends on `my-infra` at line 8 of its manifest.
fn violation(rest: &str) -> Fixture {
    let fixture = fixture(rest);
    leaves(&fixture, &["my-infra"]);
    member(
        &fixture,
        "my-domain",
        "[dependencies]\nmy-infra = { path = \"../my-infra\" }\n",
    );
    fixture
}

/// Runs the command and returns the exit code and the parsed JSON document.
fn run(cmd: &mut Command) -> (i32, Value) {
    let output = cmd.output().expect("run cargo-foundry");
    let code = output.status.code().expect("exit code");
    (code, json_document(&output.stdout))
}

/// Runs `check --format json` in the workspace root.
fn check(fixture: &Fixture) -> (i32, Value) {
    run(&mut fixture.foundry(&["check", "--format", "json"]))
}

/// The `arch.crate-dependency` result, which is the only one.
fn result(report: &Value) -> &Value {
    let results = report["results"].as_array().expect("results");
    assert_eq!(results.len(), 1, "{report}");
    assert_eq!(results[0]["rule"], "arch.crate-dependency");
    &results[0]
}

/// The diagnostics of the `arch.crate-dependency` result.
fn diagnostics(report: &Value) -> &[Value] {
    result(report)["diagnostics"]
        .as_array()
        .expect("diagnostics")
}

/// Each diagnostic's message.
fn messages(report: &Value) -> Vec<&str> {
    diagnostics(report)
        .iter()
        .map(|d| d["message"].as_str().expect("message"))
        .collect()
}

/// Asserts a failed run with exactly one diagnostic, and returns it.
fn one_violation(fixture: &Fixture) -> Value {
    let (code, report) = check(fixture);
    assert_eq!(code, 1, "{report}");
    assert_eq!(result(&report)["status"], "failed");
    let diagnostics = diagnostics(&report);
    assert_eq!(diagnostics.len(), 1, "{report}");
    diagnostics[0].clone()
}

/// Asserts a passed run with no diagnostics.
fn passes(fixture: &Fixture) {
    let (code, report) = check(fixture);
    assert_eq!(code, 0, "{report}");
    assert_eq!(result(&report)["status"], "passed");
    assert_eq!(result(&report)["diagnostics"], json!([]));
}

/// Writes an executable script to `relative` in the fixture directory.
fn script(fixture: &Fixture, relative: &str, text: &str) {
    fixture.write(relative, text);
    fs::set_permissions(fixture.path(relative), fs::Permissions::from_mode(0o755))
        .expect("chmod script");
}

/// `PATH` with the fixture directory `dir` first.
fn path_with(fixture: &Fixture, dir: &str) -> String {
    format!(
        "{}:{}",
        fixture.path(dir).display(),
        std::env::var("PATH").unwrap_or_default()
    )
}

// DES-0002 T-001 to T-006: malformed boundaries are config errors.
#[test]
fn malformed_boundaries_are_config_errors() {
    let cases = [
        ("deny = [\"my-infra\"]", "architecture.boundaries[0].from"),
        (
            "from = 1\ndeny = [\"my-infra\"]",
            "architecture.boundaries[0].from",
        ),
        (
            "from = \"a\"\ndeny = \"my-infra\"",
            "architecture.boundaries[0].deny",
        ),
        ("from = \"a\"\ndeny = []", "architecture.boundaries[0].deny"),
        (
            "from = \"a\"\ndeny = [\"b\"]\ninclude-dev = \"yes\"",
            "architecture.boundaries[0].include-dev",
        ),
        (
            "from = \"a\"\ndeny = [\"b\"]\nreason = \"\"",
            "architecture.boundaries[0].reason",
        ),
        (
            "from = \"a\"\ndeny = [\"b\"]\nreason = 5",
            "architecture.boundaries[0].reason",
        ),
        (
            "from = \"a\"\ndeny = [\"b\"]\ninclude_dev = true",
            "architecture.boundaries[0].include_dev",
        ),
        (
            "from = \"a\"\ndeny = [\"b\"]\n\n[[architecture.boundaries]]\nfrom = \"a\"\n\
             deny = [\"c\"]",
            "architecture.boundaries[1].from",
        ),
        (
            "from = \"\"\ndeny = [\"b\"]",
            "architecture.boundaries[0].from",
        ),
        (
            "from = \"a\"\ndeny = [\"my-infra?\"]",
            "architecture.boundaries[0].deny[0]",
        ),
        (
            "from = \"a\"\ndeny = [\"my infra\"]",
            "architecture.boundaries[0].deny[0]",
        ),
        (
            "from = \"a\"\ndeny = [\"café\"]",
            "architecture.boundaries[0].deny[0]",
        ),
    ];
    for (fields, key) in cases {
        let fixture = fixture(&format!("\n[[architecture.boundaries]]\n{fields}\n"));
        let (code, report) = check(&fixture);
        assert_eq!(code, 2, "{fields}: {report}");
        assert_eq!(report["status"], "config-error", "{fields}");
        assert!(report.get("results").is_none(), "{fields}");
        let keys: Vec<&str> = report["errors"]
            .as_array()
            .expect("errors")
            .iter()
            .filter_map(|error| error["key"].as_str())
            .collect();
        assert!(keys.contains(&key), "{fields}: {keys:?}");
    }
}

// DES-0002 T-007: R-007, R-008.
#[test]
fn globs_match_whole_names() {
    let fixture =
        fixture("\n[[architecture.boundaries]]\nfrom = \"my-domain\"\ndeny = [\"my-api-*\"]\n");
    leaves(&fixture, &["my-api-http", "my-api", "other-my-api-x"]);
    member(
        &fixture,
        "my-domain",
        "[dependencies]\nmy-api-http = { path = \"../my-api-http\" }\n\
         my-api = { path = \"../my-api\" }\nother-my-api-x = { path = \"../other-my-api-x\" }\n",
    );
    let diagnostic = one_violation(&fixture);
    assert!(
        diagnostic["message"]
            .as_str()
            .is_some_and(|m| m.contains("dependency on `my-api-http`")),
        "{diagnostic}"
    );

    let fixture =
        violation("\n[[architecture.boundaries]]\nfrom = \"my-domain\"\ndeny = [\"my-infra*\"]\n");
    one_violation(&fixture);
}

// DES-0002 T-008: R-009, R-010.
#[test]
fn matching_ignores_case_and_dash_underscore() {
    let fixture = fixture(DOMAIN_DENIES_INFRA);
    leaves(&fixture, &["my_infra"]);
    member(
        &fixture,
        "my-domain",
        "[dependencies]\nmy_infra = { path = \"../my_infra\" }\n",
    );
    one_violation(&fixture);

    let fixture =
        violation("\n[[architecture.boundaries]]\nfrom = \"my-domain\"\ndeny = [\"My-Infra\"]\n");
    one_violation(&fixture);
}

/// `my-domain` depends on `my-infra` under the key `infra`.
fn renamed(rest: &str) -> Fixture {
    let fixture = fixture(rest);
    leaves(&fixture, &["my-infra"]);
    member(
        &fixture,
        "my-domain",
        "[dependencies]\ninfra = { package = \"my-infra\", path = \"../my-infra\" }\n",
    );
    fixture
}

// DES-0002 T-010: R-012.
#[test]
fn renamed_dependencies_are_matched_by_package_name() {
    let diagnostic = one_violation(&renamed(DOMAIN_DENIES_INFRA));
    let message = diagnostic["message"].as_str().expect("message");
    assert!(message.contains("(declared as `infra`)"), "{message}");
    let help = diagnostic["help"].as_str().expect("help");
    assert!(
        help.starts_with("Remove `infra` from [dependencies]"),
        "{help}"
    );
    assert_eq!(diagnostic["location"]["line"], 8);
}

// DES-0002 T-011: R-013.
#[test]
fn rename_keys_and_library_names_are_not_matched() {
    passes(&renamed(
        "\n[[architecture.boundaries]]\nfrom = \"my-domain\"\ndeny = [\"infra\"]\n",
    ));

    let fixture =
        violation("\n[[architecture.boundaries]]\nfrom = \"my-domain\"\ndeny = [\"storage\"]\n");
    member(&fixture, "my-infra", "[lib]\nname = \"storage\"\n");
    passes(&fixture);
}

// DES-0002 T-012: R-014.
#[test]
fn transitive_dependencies_are_not_reported() {
    let fixture = fixture(DOMAIN_DENIES_INFRA);
    leaves(&fixture, &["my-infra"]);
    member(
        &fixture,
        "my-shared",
        "[dependencies]\nmy-infra = { path = \"../my-infra\" }\n",
    );
    member(
        &fixture,
        "my-domain",
        "[dependencies]\nmy-shared = { path = \"../my-shared\" }\n",
    );
    passes(&fixture);
}

/// `my-domain` with `my-infra` as a build dependency and `my-infra-test` as a dev
/// dependency.
fn build_and_dev(boundary_extra: &str) -> Fixture {
    let fixture = fixture(&format!(
        "\n[[architecture.boundaries]]\nfrom = \"my-domain\"\ndeny = [\"my-infra*\"]\n\
         {boundary_extra}"
    ));
    leaves(&fixture, &["my-infra", "my-infra-test"]);
    member(
        &fixture,
        "my-domain",
        "[build-dependencies]\nmy-infra = { path = \"../my-infra\" }\n\n\
         [dev-dependencies]\nmy-infra-test = { path = \"../my-infra-test\" }\n",
    );
    fixture
}

// DES-0002 T-013: R-015, R-016.
#[test]
fn build_dependencies_are_checked_and_dev_dependencies_are_not() {
    let diagnostic = one_violation(&build_and_dev(""));
    assert!(
        diagnostic["message"]
            .as_str()
            .is_some_and(|m| m.starts_with("`my-domain` has a build dependency on `my-infra`,")),
        "{diagnostic}"
    );
    assert_eq!(diagnostic["location"]["line"], 8);
}

// DES-0002 T-014: R-016.
#[test]
fn include_dev_checks_dev_dependencies() {
    let (code, report) = check(&build_and_dev("include-dev = true\n"));
    assert_eq!(code, 1, "{report}");
    let messages = messages(&report);
    assert_eq!(messages.len(), 2, "{report}");
    assert!(messages[0].contains("build dependency on `my-infra`"));
    assert!(messages[1].contains("dev dependency on `my-infra-test`"));
    assert_eq!(diagnostics(&report)[1]["location"]["line"], 11);
}

// DES-0002 T-015: R-017.
#[test]
fn optional_and_other_platform_dependencies_are_checked() {
    let fixture =
        fixture("\n[[architecture.boundaries]]\nfrom = \"my-domain\"\ndeny = [\"my-infra*\"]\n");
    leaves(&fixture, &["my-infra", "my-infra-win"]);
    member(
        &fixture,
        "my-domain",
        "[dependencies]\nmy-infra = { path = \"../my-infra\", optional = true }\n\n\
         [target.'cfg(windows)'.dependencies]\nmy-infra-win = { path = \"../my-infra-win\" }\n",
    );
    let (code, report) = check(&fixture);
    assert_eq!(code, 1, "{report}");
    let messages = messages(&report);
    assert_eq!(messages.len(), 2, "{report}");
    assert!(messages[0].contains("(optional)"), "{}", messages[0]);
    assert!(
        messages[1].contains("for target `cfg(windows)`"),
        "{}",
        messages[1]
    );
}

// DES-0002 T-016: R-018.
#[test]
fn deny_entries_that_match_nothing_report_nothing() {
    passes(&violation(
        "\n[[architecture.boundaries]]\nfrom = \"my-domain\"\ndeny = [\"sqlx\"]\n",
    ));
}

// DES-0001 T-026: a `deny` violation fails, and the human output points to `explain`.
#[test]
fn human_output_shows_the_violation() {
    let fixture = violation(DOMAIN_DENIES_INFRA);
    let output = fixture
        .foundry(&["check"])
        .output()
        .expect("run cargo-foundry");
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("crates/my-domain/Cargo.toml:8"), "{stdout}");
    assert!(
        stdout.contains("more: cargo foundry explain arch.crate-dependency"),
        "{stdout}"
    );
}

// DES-0002 T-017: R-019. Also T-026 (R-027, R-028) for the default run.
#[test]
fn manifest_path_selects_the_workspace() {
    let fixture = violation(DOMAIN_DENIES_INFRA);
    let expected = json!({ "file": "crates/my-domain/Cargo.toml", "line": 8 });
    assert_eq!(one_violation(&fixture)["location"], expected);

    let manifest = fixture.root().join("Cargo.toml");
    let manifest = manifest.to_str().expect("UTF-8 path");
    let (code, report) = run(fixture
        .foundry(&["check", "--format", "json", "--manifest-path", manifest])
        .current_dir(fixture.path("elsewhere")));
    assert_eq!(code, 1, "{report}");
    assert_eq!(diagnostics(&report)[0]["location"], expected);
    let log = fixture.shim_log();
    assert!(
        log.iter().any(|line| line
            == &format!("metadata --format-version 1 --no-deps --manifest-path {manifest}")),
        "{log:?}"
    );
}

// DES-0002 T-018: R-021.
#[test]
fn works_offline() {
    let fixture = violation(DOMAIN_DENIES_INFRA);
    fs::create_dir(fixture.path("cargo-home")).expect("create directory");
    let normal = fixture
        .foundry(&["check", "--format", "json"])
        .output()
        .expect("normal run");
    assert_eq!(normal.status.code(), Some(1));
    let offline = fixture
        .foundry(&["check", "--format", "json"])
        .env("CARGO_HOME", fixture.path("cargo-home"))
        .env("CARGO_NET_OFFLINE", "true")
        .output()
        .expect("run with an empty CARGO_HOME");
    assert_eq!(offline.status.code(), Some(1));
    assert_eq!(offline.stdout, normal.stdout);

    if !cfg!(target_os = "linux") {
        eprintln!("skipped the no-network run: `unshare -rn` needs Linux");
        return;
    }
    let unshare_works = std::process::Command::new("unshare")
        .args(["-rn", "true"])
        .status()
        .is_ok_and(|status| status.success());
    if !unshare_works {
        eprintln!("skipped the no-network run: `unshare -rn true` failed");
        return;
    }
    let sandboxed = std::process::Command::new("unshare")
        .arg("-rn")
        .arg(assert_cmd::cargo::cargo_bin("cargo-foundry"))
        .args(["foundry", "check", "--format", "json"])
        .current_dir(fixture.root())
        .env("CARGO", fixture.shim())
        .env("REAL_CARGO", env!("CARGO"))
        .env("SHIM_LOG", fixture.path("shim.log"))
        .env("CARGO_HOME", fixture.path("cargo-home"))
        .output()
        .expect("sandboxed run");
    assert_eq!(sandboxed.status.code(), Some(1));
    assert_eq!(sandboxed.stdout, normal.stdout);
}

// DES-0002 T-019: R-020.
#[test]
fn runs_the_cargo_from_the_cargo_variable() {
    let fixture = violation(DOMAIN_DENIES_INFRA);
    script(&fixture, "fake/cargo", "#!/bin/sh\nexit 1\n");
    let diagnostic = one_violation_with(
        fixture
            .foundry(&["check", "--format", "json"])
            .env("PATH", path_with(&fixture, "fake")),
    );
    assert_eq!(diagnostic["location"]["line"], 8);
    let log = fixture.shim_log();
    assert!(
        log.iter()
            .any(|line| line == "metadata --format-version 1 --no-deps"),
        "{log:?}"
    );
}

/// Like [`one_violation`], for a prepared command.
fn one_violation_with(cmd: &mut Command) -> Value {
    let (code, report) = run(cmd);
    assert_eq!(code, 1, "{report}");
    let diagnostics = diagnostics(&report);
    assert_eq!(diagnostics.len(), 1, "{report}");
    diagnostics[0].clone()
}

// DES-0002 T-020: R-023.
#[test]
fn a_broken_manifest_is_an_error() {
    let fixture = violation(DOMAIN_DENIES_INFRA);
    member(&fixture, "my-domain", "[dependencies\n");
    let (code, report) = check(&fixture);
    assert_eq!(code, 1, "{report}");
    let result = result(&report);
    assert_eq!(result["status"], "error");
    assert_eq!(result["diagnostics"], json!([]));
    let error = result["error"].as_str().expect("error reason");
    assert!(error.contains("metadata` failed"), "{error}");
    assert!(error.contains("Cargo.toml"), "{error}");
}

// DES-0002 T-022: R-024.
#[test]
fn unparseable_metadata_is_an_error() {
    let fixture = violation(DOMAIN_DENIES_INFRA);
    script(
        &fixture,
        "fake/cargo",
        "#!/bin/sh\ncase \"$1\" in\n  metadata) printf '{not json'; exit 0 ;;\n  \
         *) exec \"$REAL_CARGO\" \"$@\" ;;\nesac\n",
    );
    let (code, report) = run(fixture
        .foundry(&["check", "--format", "json"])
        .env_remove("CARGO")
        .env("PATH", path_with(&fixture, "fake")));
    assert_eq!(code, 1, "{report}");
    let result = result(&report);
    assert_eq!(result["status"], "error");
    assert_eq!(result["diagnostics"], json!([]));
    assert!(
        result["error"]
            .as_str()
            .is_some_and(|e| e.contains("could not parse")),
        "{result}"
    );
}

// DES-0002 T-023: R-025, R-026.
#[test]
fn overlapping_boundaries_give_one_diagnostic() {
    let fixture = violation(
        "\n[[architecture.boundaries]]\nfrom = \"my-*\"\ndeny = [\"my-infra\"]\n\n\
         [[architecture.boundaries]]\nfrom = \"my-domain\"\ndeny = [\"my-infra\"]\n",
    );
    let diagnostic = one_violation(&fixture);
    assert!(
        diagnostic["message"]
            .as_str()
            .is_some_and(|m| m.contains("boundary #1 forbids (from = \"my-*\"")),
        "{diagnostic}"
    );
}

// DES-0002 T-024: R-025.
#[test]
fn each_section_gives_its_own_diagnostic() {
    let fixture = fixture(DOMAIN_DENIES_INFRA);
    leaves(&fixture, &["my-infra"]);
    member(
        &fixture,
        "my-domain",
        "[dependencies]\nmy-infra = { path = \"../my-infra\" }\n\n\
         [build-dependencies]\nmy-infra = { path = \"../my-infra\" }\n",
    );
    let (code, report) = check(&fixture);
    assert_eq!(code, 1, "{report}");
    let found: Vec<(bool, &Value)> = diagnostics(&report)
        .iter()
        .map(|d| {
            let message = d["message"].as_str().expect("message");
            (message.contains("normal"), &d["location"]["line"])
        })
        .collect();
    assert_eq!(found, [(true, &json!(8)), (false, &json!(11))]);
}

// DES-0002 T-025: R-026.
#[test]
fn citation_depends_on_the_kind() {
    let fixture = fixture(
        "\n[[architecture.boundaries]]\nfrom = \"my-domain\"\ndeny = [\"my-infra\"]\n\n\
         [[architecture.boundaries]]\nfrom = \"my-*\"\ndeny = [\"my-infra\"]\ninclude-dev = true\n",
    );
    leaves(&fixture, &["my-infra"]);
    member(
        &fixture,
        "my-domain",
        "[dev-dependencies]\nmy-infra = { path = \"../my-infra\" }\n",
    );
    let diagnostic = one_violation(&fixture);
    assert!(
        diagnostic["message"]
            .as_str()
            .is_some_and(|m| m.contains("boundary #2 forbids")),
        "{diagnostic}"
    );
}

// DES-0002 T-026 and T-027: R-027, R-028.
#[test]
fn location_is_relative_to_the_workspace_root() {
    let fixture = violation(DOMAIN_DENIES_INFRA);
    let manifest = fixture.root().join("crates/my-domain/Cargo.toml");
    let manifest = manifest.to_str().expect("UTF-8 path");
    let diagnostic = one_violation_with(
        fixture
            .foundry(&["check", "--format", "json", "--manifest-path", manifest])
            .current_dir(fixture.path("elsewhere")),
    );
    assert_eq!(
        diagnostic["location"],
        json!({ "file": "crates/my-domain/Cargo.toml", "line": 8 })
    );
    assert_eq!(diagnostic["help"], VIOLATION_HELP);
}

// DES-0002 T-028: R-028.
#[test]
fn table_and_target_forms_have_lines() {
    let fixture = fixture(DOMAIN_DENIES_INFRA);
    leaves(&fixture, &["my-infra"]);
    member(
        &fixture,
        "my-domain",
        "[features]\ndefault = []\n\n[dependencies.my-infra]\npath = \"../my-infra\"\n\n\
         [target.'cfg(unix)'.dependencies]\n\
         my-infra = { path = \"../my-infra\" }\n",
    );
    let (code, report) = check(&fixture);
    assert_eq!(code, 1, "{report}");
    let found: Vec<(&Value, &str)> = diagnostics(&report)
        .iter()
        .map(|d| (&d["location"]["line"], d["help"].as_str().expect("help")))
        .collect();
    assert_eq!(found.len(), 2, "{report}");
    assert_eq!(found[0].0, &json!(10));
    assert!(
        found[0].1.contains("from [dependencies] in"),
        "{}",
        found[0].1
    );
    assert_eq!(found[1].0, &json!(14));
    assert!(
        found[1]
            .1
            .contains("from [target.'cfg(unix)'.dependencies] in"),
        "{}",
        found[1].1
    );
}

// DES-0002 T-029: R-029, R-030.
#[test]
fn message_and_help_explain_the_violation() {
    let fixture = fixture(
        "\n[[architecture.boundaries]]\nfrom = \"my-domain\"\ndeny = [\"my-infra\"]\n\
         reason = \"No I/O in domain.\"\n",
    );
    leaves(&fixture, &["my-infra"]);
    member(
        &fixture,
        "my-domain",
        "[target.'cfg(unix)'.dependencies]\n\
         infra = { package = \"my-infra\", path = \"../my-infra\" }\n",
    );
    let diagnostic = one_violation(&fixture);
    let message = diagnostic["message"].as_str().expect("message");
    for part in [
        "my-domain",
        "my-infra",
        "normal",
        "infra",
        "cfg(unix)",
        "#1",
        "from = \"my-domain\"",
        "deny entry \"my-infra\"",
        "Reason: No I/O in domain.",
    ] {
        assert!(message.contains(part), "{part:?} not in {message}");
    }
    let help = diagnostic["help"].as_str().expect("help");
    for part in ["Remove", "policy change", "own review"] {
        assert!(help.contains(part), "{part:?} not in {help}");
    }
    assert_eq!(diagnostic["level"], "deny");
    assert_eq!(diagnostic["output"], Value::Null);
}

// DES-0002 T-030: R-031.
#[test]
fn a_boundary_that_matches_no_crate_is_reported() {
    let fixture =
        fixture("\n[[architecture.boundaries]]\nfrom = \"my-dommain\"\ndeny = [\"my-infra\"]\n");
    let diagnostic = one_violation(&fixture);
    assert_eq!(
        diagnostic["message"],
        "Architecture boundary #1 (from = \"my-dommain\") matches no workspace crate, so it \
         checks nothing."
    );
    // `HEAD` has seven lines and a blank line follows it.
    assert_eq!(
        diagnostic["location"],
        json!({ "file": "foundry.toml", "line": 9 })
    );
}

// DES-0002 T-031: R-032.
#[test]
fn order_is_deterministic() {
    let fixture = fixture(
        "\n[[architecture.boundaries]]\nfrom = \"my-*\"\ndeny = [\"my-infra\"]\n\n\
         [[architecture.boundaries]]\nfrom = \"gone\"\ndeny = [\"my-infra\"]\n",
    );
    leaves(&fixture, &["my-infra", "my_infra"]);
    member(
        &fixture,
        "my-domain",
        "[target.'cfg(unix)'.dependencies]\nmy-infra = { path = \"../my-infra\" }\n\n\
         [dependencies]\nmy-infra = { path = \"../my-infra\" }\n",
    );
    // Cargo reads the target as `cfg(unix)`, which differs from the key as written, so
    // this declaration has no line.
    member(
        &fixture,
        "my_domain",
        "[target.\"cfg( unix )\".dependencies]\nmy_infra = { path = \"../my_infra\" }\n\n\
         [dependencies]\nmy-infra = { path = \"../my-infra\" }\n",
    );
    member(
        &fixture,
        "my-api",
        "[build-dependencies]\nmy-infra = { path = \"../my-infra\" }\n",
    );
    let workspace = |members: &[&str]| {
        let members: Vec<String> = members.iter().map(|m| format!("\"crates/{m}\"")).collect();
        fixture.write(
            "ws/Cargo.toml",
            &format!(
                "[workspace]\nresolver = \"3\"\nmembers = [{}]\n",
                members.join(", ")
            ),
        );
    };
    let all = [
        "a",
        "my-api",
        "my-domain",
        "my-infra",
        "my_domain",
        "my_infra",
    ];
    workspace(&all);
    let first = fixture
        .foundry(&["check", "--format", "json"])
        .output()
        .expect("first run");
    let reversed: Vec<&str> = all.iter().rev().copied().collect();
    workspace(&reversed);
    let second = fixture
        .foundry(&["check", "--format", "json"])
        .output()
        .expect("second run");
    assert_eq!(first.stdout, second.stdout);

    let report = json_document(&first.stdout);
    let found: Vec<(String, Value)> = diagnostics(&report)
        .iter()
        .map(|d| {
            let message = d["message"].as_str().expect("message");
            let head = message.split(", which").next().unwrap_or_default();
            (head.to_owned(), d["location"]["line"].clone())
        })
        .collect();
    let expected = [
        ("`my-api` has a build dependency on `my-infra`", json!(8)),
        (
            "`my-domain` has a normal dependency on `my-infra`",
            json!(11),
        ),
        (
            "`my-domain` has a normal dependency on `my-infra` for target `cfg(unix)`",
            json!(8),
        ),
        (
            "`my_domain` has a normal dependency on `my-infra`",
            json!(11),
        ),
        (
            "`my_domain` has a normal dependency on `my_infra` for target `cfg(unix)`",
            Value::Null,
        ),
        (
            "Architecture boundary #2 (from = \"gone\") matches no workspace crate, so it \
             checks nothing.",
            json!(13),
        ),
    ];
    let expected: Vec<(String, Value)> = expected
        .into_iter()
        .map(|(head, line)| (head.to_owned(), line))
        .collect();
    assert_eq!(found, expected);
}

// DES-0002 T-032: R-033, R-034.
#[test]
fn no_boundaries_passes_with_a_note() {
    let fixture = fixture("\"arch.crate-dependency\" = \"deny\"\n");
    let (code, report) = check(&fixture);
    assert_eq!(code, 0, "{report}");
    let result = result(&report);
    assert_eq!(result["status"], "passed");
    assert_eq!(
        result["notes"],
        json!(["no architecture boundaries configured"])
    );
    assert!(
        fixture
            .shim_log()
            .iter()
            .all(|line| !line.starts_with("metadata")),
        "{:?}",
        fixture.shim_log()
    );

    fixture
        .foundry(&["check"])
        .assert()
        .code(0)
        .stdout(predicates::str::contains(
            "note: no architecture boundaries configured",
        ));
}

// DES-0002 T-034: R-036.
#[test]
fn default_level_is_deny_and_warn_does_not_fail() {
    let fixture = violation(DOMAIN_DENIES_INFRA);
    assert_eq!(one_violation(&fixture)["level"], "deny");

    let fixture = Fixture::with_config(&format!(
        "{HEAD}\"arch.crate-dependency\" = \"warn\"\n{DOMAIN_DENIES_INFRA}"
    ));
    leaves(&fixture, &["my-infra"]);
    member(
        &fixture,
        "my-domain",
        "[dependencies]\nmy-infra = { path = \"../my-infra\" }\n",
    );
    let (code, report) = check(&fixture);
    assert_eq!(code, 0, "{report}");
    assert_eq!(result(&report)["status"], "failed");
    let diagnostics = diagnostics(&report);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0]["level"], "warn");
}

/// `crates/legacy` depends on `my-infra` (and on `my-api-http` when `api` is set), and
/// an exception covers its `Cargo.toml`.
fn legacy(api: bool) -> Fixture {
    let fixture = fixture(
        "\n[[architecture.boundaries]]\nfrom = \"legacy\"\ndeny = [\"my-infra\", \"my-api-*\"]\n\n\
         [[exceptions]]\nrule = \"arch.crate-dependency\"\npath = \"crates/legacy/Cargo.toml\"\n\
         reason = \"Tracked in #12\"\n",
    );
    leaves(&fixture, &["my-infra", "my-api-http"]);
    let mut deps = "[dependencies]\nmy-infra = { path = \"../my-infra\" }\n".to_owned();
    if api {
        deps.push_str("my-api-http = { path = \"../my-api-http\" }\n");
    }
    member(&fixture, "legacy", &deps);
    fixture
}

/// Asserts that the run passed and that each diagnostic is excepted by exception 0.
fn all_excepted(fixture: &Fixture, count: usize, reason: &str) {
    let (code, report) = check(fixture);
    assert_eq!(code, 0, "{report}");
    assert_eq!(result(&report)["status"], "passed");
    let diagnostics = diagnostics(&report);
    assert_eq!(diagnostics.len(), count, "{report}");
    for diagnostic in diagnostics {
        assert_eq!(
            diagnostic["excepted"],
            json!({ "reason": reason, "index": 0 })
        );
    }
}

// DES-0002 T-035: R-037.
#[test]
fn exceptions_match_the_manifest() {
    all_excepted(&legacy(false), 1, "Tracked in #12");
}

// DES-0002 T-036: R-037.
#[test]
fn exceptions_match_stale_boundaries_in_foundry_toml() {
    let fixture = fixture(
        "\n[[architecture.boundaries]]\nfrom = \"my-dommain\"\ndeny = [\"my-infra\"]\n\n\
         [[exceptions]]\nrule = \"arch.crate-dependency\"\npath = \"foundry.toml\"\n\
         reason = \"Crate being added in #20\"\n",
    );
    all_excepted(&fixture, 1, "Crate being added in #20");
}

// DES-0002 T-037: R-037. Documents the known bypass in DES-0002 section 3.5.
#[test]
fn exceptions_cover_later_violations_in_the_same_manifest() {
    all_excepted(&legacy(true), 2, "Tracked in #12");
}
