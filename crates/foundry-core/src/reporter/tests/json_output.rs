use serde_json::json;

use super::{config_error, design_report, json_text, no_workspace, parse, text};
use crate::reporter::json;

// DES-0001 R-023 and the JSON example of section 3.2.2, "Output".
#[test]
fn json_report_has_the_design_fields() {
    let value = parse(&json_text(&design_report()));
    assert_eq!(value["schema-version"], 1);
    assert_eq!(value["status"], "failed");
    assert_eq!(
        value["summary"],
        json!({ "passed": 1, "failed": 1, "error": 1, "not-run": 0 })
    );
    assert_eq!(
        value["results"][2],
        json!({
            "rule": "example.no-todo", "level": "deny", "status": "failed",
            "error": null, "error-help": null, "notes": [],
            "diagnostics": [
                {
                    "rule": "example.no-todo", "level": "deny",
                    "message": "`TODO` comment left in code",
                    "location": { "file": "crates/app/src/main.rs", "line": 14 },
                    "help": "finish the work or open an issue and remove the comment",
                    "output": null, "excepted": null
                },
                {
                    "rule": "example.no-todo", "level": "deny",
                    "message": "`TODO` comment left in code",
                    "location": { "file": "crates/legacy/src/lib.rs", "line": 9 },
                    "help": null,
                    "output": null,
                    "excepted": { "reason": "Migration tracked in #12", "index": 0 }
                }
            ]
        })
    );
    assert_eq!(
        value["results"][0],
        json!({
            "rule": "example.external-tool", "level": "deny", "status": "error",
            "error": "could not run `some-tool`: not installed",
            "error-help": "Install `some-tool` and run again.",
            "notes": [], "diagnostics": []
        })
    );
    assert_eq!(value["disabled"], json!([]));
    assert_eq!(value["unused-exceptions"], json!([]));
}

// DES-0001 R-009, R-023: the config-error document, with nulls for empty fields.
#[test]
fn config_errors_json_has_the_design_fields() {
    let errors = [
        config_error(
            Some(r#"rules."example.max-size".level"#),
            "invalid level",
            Some("use one of"),
        ),
        no_workspace(),
    ];
    let value = parse(&text(|out| json::write_config_errors(&errors, out)));
    assert_eq!(
        value,
        json!({
            "schema-version": 1,
            "status": "config-error",
            "errors": [
                {
                    "file": "foundry.toml", "line": 6, "column": 1,
                    "key": "rules.\"example.max-size\".level",
                    "message": "invalid level", "help": "use one of"
                },
                {
                    "file": null, "line": null, "column": null, "key": null,
                    "message": "no Cargo workspace found\ncould not find `Cargo.toml`",
                    "help": null
                }
            ]
        })
    );
}
