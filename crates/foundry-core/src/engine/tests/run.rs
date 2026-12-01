use crate::report::{OverallStatus, Status};
use crate::test_support::{fails, fake, run, running};

// DES-0001 R-014: errors and every kind of panic are `error` with a non-empty reason;
// the run goes on and fails.
#[test]
fn rule_errors_and_crashes_are_errors_that_fail_deny() {
    let rules = vec![
        running("t.a", |_| {
            fails("could not run `some-tool`", Some("install it"))
        }),
        running("t.b", |_| panic!("boom {}", 42)),
        running("t.c", |_| panic!("static boom")),
        running("t.d", |_| std::panic::panic_any(7_u32)),
        running("t.e", |_| fails("  ", None)),
        fake("t.f"),
    ];
    let report = run(rules, "");
    let errors: Vec<(Status, Option<&str>, Option<&str>)> = report
        .results()
        .iter()
        .map(|r| {
            let error = r.error();
            (
                r.status(),
                error.map(|e| e.reason.as_str()),
                error.and_then(|e| e.help.as_deref()),
            )
        })
        .collect();
    assert_eq!(
        errors,
        [
            (
                Status::Error,
                Some("could not run `some-tool`"),
                Some("install it")
            ),
            (Status::Error, Some("rule crashed: boom 42"), None),
            (Status::Error, Some("rule crashed: static boom"), None),
            (Status::Error, Some("rule crashed"), None),
            (
                Status::Error,
                Some("rule returned an error without a reason"),
                None
            ),
            (Status::Passed, None, None),
        ]
    );
    assert_eq!(report.status(), OverallStatus::Failed);
}
