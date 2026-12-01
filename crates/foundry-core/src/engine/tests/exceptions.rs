use crate::report::Status;
use crate::test_support::{
    fails, fake, finds, finds_legacy, problem, result, run, run_skipping, running,
};

// DES-0001 R-017: one active problem fails the rule even when another is excepted, and
// an exception applies only to its own rule.
#[test]
fn rule_fails_when_any_problem_is_active() {
    let rules = vec![
        running("t.a", |_| {
            finds(vec![
                problem("excepted", "crates/legacy/src/lib.rs", 9),
                problem("active", "crates/app/src/main.rs", 14),
            ])
        }),
        running("t.b", finds_legacy),
    ];
    let report = run(
        rules,
        "[[exceptions]]\nrule = \"t.a\"\npath = \"crates/legacy/**\"\nreason = \"r\"\n",
    );
    let a = result(&report, "t.a");
    assert_eq!(a.status(), Status::Failed);
    let excepted: Vec<bool> = a
        .diagnostics()
        .iter()
        .map(|d| d.excepted.is_some())
        .collect();
    assert_eq!(excepted, [true, false]);
    assert_eq!(result(&report, "t.b").status(), Status::Failed);
}

// DES-0001 R-019: only a rule that finished can show an exception is stale, so an
// exception of a rule that errored, was skipped or is `allow` is not listed as unused.
#[test]
fn exception_of_a_rule_that_did_not_finish_is_not_unused() {
    let rules = vec![
        fake("t.done"),
        running("t.error", |_| fails("tool missing", None)),
        fake("t.skipped"),
        fake("t.allowed"),
    ];
    let body = ["t.done", "t.error", "t.skipped", "t.allowed"]
        .iter()
        .map(|id| {
            format!(
                "[[exceptions]]\nrule = \"{id}\"\npath = \"crates/legacy/**\"\nreason = \"r\"\n"
            )
        })
        .collect::<String>();
    let report = run_skipping(
        rules,
        &format!("[rules]\n\"t.allowed\" = \"allow\"\n{body}"),
        &["t.skipped"],
    );
    let unused: Vec<(usize, &str)> = report
        .unused_exceptions()
        .iter()
        .map(|exception| (exception.index, exception.rule.as_str()))
        .collect();
    assert_eq!(unused, [(0, "t.done")]);
}
