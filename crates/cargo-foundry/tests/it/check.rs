use serde_json::{Value, json};

use crate::rules;
use crate::support::{Fixture, result, result_ids, run, skipping};

const VERSION: &str = "schema-version = 1\n";

/// The results' `(rule, level, status)`, in report order.
fn statuses(report: &Value) -> Vec<(String, String, String)> {
    report["results"]
        .as_array()
        .expect("results")
        .iter()
        .map(|r| {
            let text = |key: &str| r[key].as_str().unwrap_or_default().to_owned();
            (text("rule"), text("level"), text("status"))
        })
        .collect()
}

fn row(rule: &str, level: &str, status: &str) -> (String, String, String) {
    (rule.to_owned(), level.to_owned(), status.to_owned())
}

// DES-0001 T-003: a valid root `foundry.toml` and a broken one in a member; `check` from
// the member, and with `--manifest-path` to the member, uses the root file only.
#[test]
fn only_the_root_config_is_used() {
    let fixture =
        Fixture::with_config(&format!("{VERSION}[rules]\n\"test.problem\" = \"allow\"\n"));
    fixture.write("ws/crates/app/foundry.toml", "this is [not valid\n");
    let registry = rules::registry(&["test.pass", "test.problem"]);
    let expected = json!(["test.problem"]);

    let env = cargo_foundry::Env {
        current_dir: Some(fixture.root().join("crates/app")),
        ..fixture.env()
    };
    let from_member = run(
        &registry,
        &Default::default(),
        &env,
        &["check", "--format", "json"],
    )
    .expect_code(0)
    .json();
    assert_eq!(from_member["disabled"], expected, "{from_member:#}");
    assert_eq!(result_ids(&from_member), ["test.pass"]);

    let manifest = fixture.root().join("crates/app/Cargo.toml");
    let manifest = manifest.to_str().expect("UTF-8 path");
    let env = cargo_foundry::Env {
        current_dir: Some(fixture.path("elsewhere")),
        ..fixture.env()
    };
    let args = ["check", "--format", "json", "--manifest-path", manifest];
    let with_manifest = run(&registry, &Default::default(), &env, &args).expect_code(0);
    assert_eq!(with_manifest.json(), from_member);
}

// DES-0001 T-005: without `foundry.toml`, and with only `schema-version = 1`, the results
// are the same: every rule at its default level with default parameters (R-005, R-006).
#[test]
fn missing_config_is_the_default_config() {
    let registry = rules::registry(&["test.off", "test.params", "test.pass", "test.problem"]);
    let human = |fixture: &Fixture| fixture.run(&registry, &["check"]);
    let json = |fixture: &Fixture| fixture.run(&registry, &["check", "--format", "json"]);

    let without = Fixture::new();
    let minimal = Fixture::with_config(VERSION);
    assert_eq!(human(&without), human(&minimal));
    let report = json(&without).expect_code(1).json();
    assert_eq!(report, json(&minimal).json());

    assert_eq!(
        result(&report, "test.params")["notes"],
        json!(["limit=500 name=\"main\" strict=false"])
    );
    assert_eq!(
        result(&report, "test.problem")["diagnostics"][0]["location"],
        json!({ "file": "crates/legacy/src/lib.rs", "line": 9 })
    );
}

// DES-0001 T-010: with only `schema-version`, each rule runs at its default level.
#[test]
fn unlisted_rules_use_their_default_level() {
    let fixture = Fixture::with_config(VERSION);
    let registry = rules::registry(&["test.off", "test.params", "test.pass"]);
    let report = fixture.check_json(&registry, 0);
    assert_eq!(
        statuses(&report),
        [
            row("test.params", "warn", "passed"),
            row("test.pass", "deny", "passed"),
        ]
    );
    assert_eq!(report["disabled"], json!(["test.off"]));
}

// DES-0001 T-011: two `deny`, one `warn` and two `allow` rules give three results, in
// rule-ID order, and two disabled rules.
#[test]
fn enabled_rules_have_results_and_allow_rules_are_disabled() {
    let fixture = Fixture::with_config(&format!(
        "{VERSION}[rules]\n\"test.note\" = \"warn\"\n\"test.params\" = \"deny\"\n\
         \"test.fails\" = \"allow\"\n"
    ));
    let registry = rules::registry(&[
        "test.fails",
        "test.note",
        "test.off",
        "test.params",
        "test.pass",
    ]);
    let report = fixture.check_json(&registry, 0);
    assert_eq!(
        statuses(&report),
        [
            row("test.note", "warn", "passed"),
            row("test.params", "deny", "passed"),
            row("test.pass", "deny", "passed"),
        ]
    );
    assert_eq!(report["disabled"], json!(["test.fails", "test.off"]));
    assert_eq!(
        report["summary"],
        json!({ "passed": 3, "failed": 0, "error": 0, "not-run": 0 })
    );
}

// DES-0001 T-012: a `deny` rule that fails to run and one that crashes are both `error`
// with a reason, and the check exits 1 (R-014, R-021).
#[test]
fn rules_that_fail_to_run_or_crash_are_errors() {
    let fixture = Fixture::new();
    let registry = rules::registry(&["test.crash", "test.fails", "test.pass"]);
    let report = fixture.check_json(&registry, 1);
    assert_eq!(report["status"], "failed");
    let crash = result(&report, "test.crash");
    assert_eq!(crash["status"], "error");
    assert_eq!(crash["error"], "rule crashed: test crash");
    let fails = result(&report, "test.fails");
    assert_eq!(fails["status"], "error");
    assert_eq!(fails["error"], "could not run `some-tool`: not installed");
    assert_eq!(fails["error-help"], "Install `some-tool` and run again.");
    assert_eq!(result(&report, "test.pass")["status"], "passed");
    assert_eq!(
        report["summary"],
        json!({ "passed": 1, "failed": 0, "error": 2, "not-run": 0 })
    );

    let human = fixture.run(&registry, &["check"]).expect_code(1);
    assert!(
        human
            .stdout
            .contains("ERROR  test.crash  (deny)  rule crashed: test crash\n"),
        "{}",
        human.stdout
    );
    assert!(
        human.stdout.ends_with("Result: FAILED. deny: 2 errors.\n"),
        "{}",
        human.stdout
    );
}

// DES-0001 T-013: a skipped rule is `not-run`, is not counted or shown as passed, and the
// overall status is `incomplete` with exit 0.
#[test]
fn skipped_rule_is_not_run_and_the_check_is_incomplete() {
    let fixture = Fixture::new();
    let registry = rules::registry(&["test.note", "test.pass", "test.touch"]);
    let options = skipping(&["test.touch"]);
    let env = fixture.env();
    let report = run(&registry, &options, &env, &["check", "--format", "json"])
        .expect_code(0)
        .json();
    assert_eq!(report["status"], "incomplete");
    assert_eq!(result(&report, "test.touch")["status"], "not-run");
    assert_eq!(
        report["summary"],
        json!({ "passed": 2, "failed": 0, "error": 0, "not-run": 1 })
    );
    assert!(
        !fixture.root().join(rules::MARKER).exists(),
        "skipped rule ran"
    );

    let human = run(&registry, &options, &env, &["check"]).expect_code(0);
    let line = human
        .stdout
        .lines()
        .find(|line| line.contains("test.touch"))
        .expect("a line for the skipped rule");
    assert!(line.starts_with("SKIP"), "{line}");
    assert!(!line.contains("PASS"), "{line}");
    assert!(
        human
            .stdout
            .ends_with("Result: INCOMPLETE. deny: 1 not run.\n"),
        "{}",
        human.stdout
    );
}

// DES-0001 T-014: a rule with no problems and one note passes, the note is shown, and the
// check exits 0.
#[test]
fn notes_do_not_change_the_status() {
    let fixture = Fixture::new();
    let registry = rules::registry(&["test.note"]);
    let report = fixture.check_json(&registry, 0);
    assert_eq!(report["status"], "passed");
    let note = result(&report, "test.note");
    assert_eq!(note["status"], "passed");
    assert_eq!(note["notes"], json!(["test note"]));

    let human = fixture.run(&registry, &["check"]).expect_code(0);
    assert!(
        human.stdout.contains("  note: test note\n"),
        "{}",
        human.stdout
    );
}

// DES-0001 T-018: a problem on line 1 of `crates/app/src/main.rs` is reported with that
// root-relative path and line 1 (R-020).
#[test]
fn locations_are_root_relative() {
    let fixture = Fixture::with_config(&format!(
        "{VERSION}[rules]\n\"test.problem\" = {{ level = \"deny\", file = \"crates/app/src/main.rs\", line = 1 }}\n"
    ));
    let registry = rules::registry(&["test.problem"]);
    let report = fixture.check_json(&registry, 1);
    assert_eq!(
        result(&report, "test.problem")["diagnostics"][0]["location"],
        json!({ "file": "crates/app/src/main.rs", "line": 1 })
    );
    let human = fixture.run(&registry, &["check"]);
    assert!(
        human.stdout.contains("    --> crates/app/src/main.rs:1\n"),
        "{}",
        human.stdout
    );
}

// DES-0001 T-019: the same problem at `deny` exits 1; at `warn` it is shown and exits 0
// (R-021, R-022). A `warn` rule's error does not change the exit code either.
#[test]
fn deny_fails_the_check_and_warn_does_not() {
    let registry = rules::registry(&["test.fails", "test.problem"]);
    let at = |level: &str| {
        Fixture::with_config(&format!(
            "{VERSION}[rules]\n\"test.problem\" = \"{level}\"\n\"test.fails\" = \"{level}\"\n"
        ))
    };

    let deny = at("deny");
    let report = deny.check_json(&registry, 1);
    assert_eq!(report["status"], "failed");
    assert_eq!(result(&report, "test.problem")["status"], "failed");

    let warn = at("warn");
    let report = warn.check_json(&registry, 0);
    assert_eq!(report["status"], "passed");
    let problem = result(&report, "test.problem");
    assert_eq!(problem["status"], "failed");
    assert_eq!(problem["diagnostics"][0]["level"], "warn");
    assert_eq!(problem["diagnostics"][0]["message"], "test problem");
    assert_eq!(result(&report, "test.fails")["status"], "error");

    let human = warn.run(&registry, &["check"]).expect_code(0);
    assert!(
        human.stdout.contains("  warn: test problem\n"),
        "{}",
        human.stdout
    );
    assert!(
        human
            .stdout
            .contains("ERROR  test.fails    (warn)  could not run `some-tool`"),
        "{}",
        human.stdout
    );
    assert!(
        human
            .stdout
            .ends_with("Result: PASSED. warn: 1 failed, 1 error.\n"),
        "{}",
        human.stdout
    );
}
