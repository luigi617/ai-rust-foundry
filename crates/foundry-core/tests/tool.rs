//! Library tests of the tool rules (DES-0003 section 5).

use foundry_core::config::Config;
use foundry_core::{CheckContext, CheckOptions, Status, check};

// DES-0003 T-012
#[test]
fn cargo_that_cannot_start_is_an_error_for_every_tool_rule() {
    let config = Config::parse(
        r#"schema-version = 1
[rules]
"arch.crate-dependency" = "allow"
"integrity.policy-weakening" = "allow"
"#,
    )
    .expect("valid config");
    let root = tempfile::tempdir().expect("temporary directory");
    let ctx = CheckContext::new(root.path(), "/nonexistent/cargo");

    let report = check(&config, &ctx, &CheckOptions::default());

    let ids: Vec<&str> = report.results().iter().map(|r| r.rule().as_str()).collect();
    assert_eq!(ids, ["tool.clippy", "tool.fmt", "tool.test"]);
    for result in report.results() {
        assert_eq!(result.status(), Status::Error, "{}", result.rule());
        let error = result.error().expect("an error");
        assert!(
            error.reason.contains("/nonexistent/cargo"),
            "{}",
            error.reason
        );
        assert!(result.diagnostics().is_empty());
    }
}
