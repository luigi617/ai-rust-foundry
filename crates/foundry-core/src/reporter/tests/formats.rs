use serde_json::json;

use super::{human_text, json_text, parse};
use crate::test_support::{fails, fake, finds, problem, run, running};

// DES-0001 R-013, R-022: disabled rules, and `warn` problems and errors that are shown
// without failing.
#[test]
fn disabled_rules_and_warn_results_in_both_formats() {
    let rules = vec![
        running("t.a", |_| finds(vec![problem("first", "b.rs", 2)])),
        running("t.b", |_| fails("no tool", None)),
        fake("t.c"),
        fake("t.d"),
    ];
    let report = run(
        rules,
        "[rules]\n\"t.a\" = \"warn\"\n\"t.b\" = \"warn\"\n\"t.c\" = \"allow\"\n\"t.d\" = \"allow\"\n",
    );
    assert_eq!(
        human_text(&report, false),
        "\
FAIL   t.a  (warn)  1 violation
  warn: first
    --> b.rs:2
  more: cargo foundry explain t.a
ERROR  t.b  (warn)  no tool
  more: cargo foundry explain t.b
disabled: t.c, t.d

Result: PASSED. warn: 1 failed, 1 error.
"
    );
    let value = parse(&json_text(&report));
    assert_eq!(value["status"], "passed");
    assert_eq!(value["disabled"], json!(["t.c", "t.d"]));
}
