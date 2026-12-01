use serde_json::json;

use crate::rules;
use crate::support::{Fixture, result};

fn exception(rule: &str, path: &str, reason: &str) -> String {
    format!("[[exceptions]]\nrule = \"{rule}\"\npath = \"{path}\"\nreason = \"{reason}\"\n")
}

// DES-0001 T-015: with two matching exceptions, the first one's reason is used,
// the rule passes and the second exception is unused (R-017).
#[test]
fn first_matching_exception_applies() {
    let fixture = Fixture::with_config(&format!(
        "schema-version = 1\n{}{}",
        exception(
            "test.problem",
            "crates/legacy/**",
            "Migration tracked in #12"
        ),
        exception("test.problem", "crates/*/src/lib.rs", "second"),
    ));
    let registry = rules::registry(&["test.problem"]);
    let report = fixture.check_json(&registry, 0);
    assert_eq!(report["status"], "passed");
    let problem = result(&report, "test.problem");
    assert_eq!(problem["status"], "passed");
    let diagnostic = &problem["diagnostics"][0];
    assert_eq!(diagnostic["message"], "test problem");
    assert_eq!(
        diagnostic["excepted"],
        json!({ "reason": "Migration tracked in #12", "index": 0 })
    );
    assert_eq!(
        report["unused-exceptions"],
        json!([{
            "index": 1, "rule": "test.problem", "path": "crates/*/src/lib.rs", "reason": "second"
        }])
    );

    let human = fixture.run(&registry, &["check"]).expect_code(0);
    assert!(
        human.stdout.contains(
            "  excepted: test problem\n    --> crates/legacy/src/lib.rs:9\n    \
             help: remove the problem\n    reason: Migration tracked in #12 (exception #0)\n"
        ),
        "{}",
        human.stdout
    );
}

// DES-0001 T-016: a problem without a file is not excepted, even by `path = "**"`, and
// the rule fails (R-018).
#[test]
fn problem_without_a_file_is_not_excepted() {
    let fixture = Fixture::with_config(&format!(
        "schema-version = 1\n{}",
        exception("test.no-file", "**", "everything")
    ));
    let report = fixture.check_json(&rules::registry(&["test.no-file"]), 1);
    let no_file = result(&report, "test.no-file");
    assert_eq!(no_file["status"], "failed");
    assert_eq!(no_file["diagnostics"][0]["location"], json!(null));
    assert_eq!(no_file["diagnostics"][0]["excepted"], json!(null));
    assert_eq!(report["unused-exceptions"][0]["index"], 0);
}

// DES-0001 T-017: an exception that matches nothing is listed as unused and does not
// change the exit code (R-019), for a passing and for a failing check.
#[test]
fn unused_exception_is_listed_and_keeps_the_exit_code() {
    let unused = exception("test.pass", "crates/other/**", "stale");
    for (rules, code) in [(&["test.pass"][..], 0), (&["test.pass", "test.problem"], 1)] {
        let registry = rules::registry(rules);
        let without = Fixture::new().check_json(&registry, code);
        let fixture = Fixture::with_config(&format!("schema-version = 1\n{unused}"));
        let report = fixture.check_json(&registry, code);
        assert_eq!(report["status"], without["status"]);
        assert_eq!(
            report["unused-exceptions"],
            json!([{ "index": 0, "rule": "test.pass", "path": "crates/other/**", "reason": "stale" }])
        );
        let human = fixture.run(&registry, &["check"]).expect_code(code);
        assert!(
            human.stdout.contains(
                "unused exceptions:\n  exception #0: test.pass `crates/other/**`\n    reason: stale\n"
            ),
            "{}",
            human.stdout
        );
    }
}
