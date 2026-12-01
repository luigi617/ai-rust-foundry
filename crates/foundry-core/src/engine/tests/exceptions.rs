use crate::report::Status;
use crate::test_support::{finds, finds_legacy, problem, result, run, running};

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
