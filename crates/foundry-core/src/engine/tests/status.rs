use crate::report::{OverallStatus, Status, Summary};
use crate::test_support::{fake, finds_legacy, ids, run, run_skipping, running};

// DES-0001 section 3.2.2, "Overall result and exit code": a deny failure wins over
// not-run, and skipping an `allow` rule gives no result.
#[test]
fn deny_failure_wins_over_not_run() {
    let rules = vec![running("t.a", finds_legacy), fake("t.b"), fake("t.c")];
    let report = run_skipping(rules, "[rules]\n\"t.c\" = \"allow\"\n", &["t.b", "t.c"]);
    assert_eq!(ids(report.results()), ["t.a", "t.b"]);
    assert_eq!(report.status(), OverallStatus::Failed);
}

// DES-0001 section 3.2.2, "Results" and "Overall result and exit code": status names.
#[test]
fn status_names() {
    let report = run(vec![fake("t.a"), fake("t.b")], "");
    assert_eq!(report.status(), OverallStatus::Passed);
    assert_eq!(
        report.summary(),
        Summary {
            passed: 2,
            ..Summary::default()
        }
    );
    let statuses = [
        Status::Passed,
        Status::Failed,
        Status::Error,
        Status::NotRun,
    ];
    let text: Vec<&str> = statuses.iter().map(|s| s.as_str()).collect();
    assert_eq!(text, ["passed", "failed", "error", "not-run"]);
    let overall = [
        OverallStatus::Passed,
        OverallStatus::Failed,
        OverallStatus::Incomplete,
    ];
    let text: Vec<&str> = overall.iter().map(|s| s.as_str()).collect();
    assert_eq!(text, ["passed", "failed", "incomplete"]);
}
