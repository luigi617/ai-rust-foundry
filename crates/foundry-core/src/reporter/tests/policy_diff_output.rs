use serde_json::json;

use super::{config_error, parse, text};
use crate::reporter::{human, json};
use crate::rule::{Level, Param, ParamValue};
use crate::test_support::{Fake, fake, registry};
use crate::{BaseFile, PolicyDiff, config::Config};

const BASE: &str = "schema-version = 1\n\n[rules]\n\"example.no-todo\" = \"deny\"\n\n\
                    \"example.max-size\" = { level = \"warn\", limit = 500 }\n\
                    \"example.other\" = \"deny\"\n\"example.gone\" = \"deny\"\n";

/// The weaker changes of the DES-0002 overview, plus a removed entry; the base names
/// an unknown rule, which gives a note.
const CURRENT: &str = "schema-version = 1\n\n# Policy\n[rules]\n\n\
                       \"example.no-todo\" = \"warn\"\n\n\n\
                       \"example.max-size\" = { level = \"warn\", limit = 800 }\n\n\n\n\
                       [[exceptions]]\nrule = \"example.no-todo\"\npath = \"crates/**\"\n\
                       reason = \"later\"\n";

fn design_diff(current: &str) -> PolicyDiff {
    let registry = registry(vec![
        fake("example.no-todo"),
        Fake {
            default_level: Level::Warn,
            params: vec![Param {
                name: "limit",
                default: ParamValue::Integer(500),
            }],
            ..fake("example.max-size")
        },
        Fake {
            default_level: Level::Warn,
            ..fake("example.other")
        },
    ]);
    let config = Config::parse(current, &registry).expect("valid");
    PolicyDiff::compare(&config, &BaseFile::Contents(BASE.as_bytes().to_vec()))
}

// DES-0002 section 3.1: the human output of the overview, with a base line and a note.
#[test]
fn human_policy_diff_lists_changes_notes_and_the_result() {
    let out = text(|out| human::write_policy_diff(&design_diff(CURRENT), false, out));
    assert_eq!(
        out,
        "WEAKER  `example.no-todo` lowered from deny to warn\n  --> foundry.toml:6\n\
         WEAKER  `example.max-size` parameter `limit` changed from 500 to 800\n  \
         --> foundry.toml:9\n\
         WEAKER  new exception for `example.no-todo` on `crates/**`: \"later\"\n  \
         --> foundry.toml:13\n\
         WEAKER  `example.other` lowered from deny to warn\n  --> foundry.toml:7 (base)\n\
         note: the base `foundry.toml` names unknown rule ID `example.gone` on line 8; that \
         entry is skipped\n\n\
         Result: WEAKER. 4 changes. Undo them and fix the code, or ask a maintainer to \
         approve them.\n"
    );
    let colored = text(|out| human::write_policy_diff(&design_diff(CURRENT), true, out));
    assert!(colored.contains("\x1b[31mWEAKER\x1b[0m"), "{colored}");
}

// DES-0002 section 3.2: one change is "it", not "them".
#[test]
fn human_policy_diff_one_change() {
    let one = BASE.replace("\"example.gone\" = \"deny\"\n", "").replace(
        "\"example.other\" = \"deny\"",
        "\"example.other\" = \"warn\"",
    );
    let out = text(|out| human::write_policy_diff(&design_diff(&one), false, out));
    assert!(
        out.ends_with(
            "Result: WEAKER. 1 change. Undo it and fix the code, or ask a maintainer to \
             approve it.\n"
        ),
        "{out}"
    );
}

// DES-0002 R-008, R-009: the passed and error results in human output.
#[test]
fn human_policy_diff_passed_and_error() {
    let passed = text(|out| {
        human::write_policy_diff(
            &design_diff(&BASE.replace("\"example.gone\" = \"deny\"\n", "")),
            false,
            out,
        )
    });
    assert_eq!(
        passed,
        "note: the base `foundry.toml` names unknown rule ID `example.gone` on line 8; that \
         entry is skipped\n\nResult: PASSED. Nothing is weaker than the base.\n"
    );
    let error = PolicyDiff::error(vec![config_error(None, "bad", Some("fix it"))]);
    assert_eq!(
        text(|out| human::write_policy_diff(&error, false, out)),
        "error: bad\n  --> foundry.toml:6:1\n  help: fix it\n\nResult: ERROR. 1 error.\n"
    );
}

// DES-0002 R-011: the JSON document has the fields of section 3.2, "Output".
#[test]
fn json_policy_diff_has_the_design_fields() {
    let value = parse(&text(|out| {
        json::write_policy_diff(&design_diff(CURRENT), out)
    }));
    assert_eq!(value["schema-version"], 1);
    assert_eq!(value["status"], "weaker");
    assert_eq!(
        value["changes"][0],
        json!({
            "kind": "level-lowered",
            "rule": "example.no-todo",
            "message": "`example.no-todo` lowered from deny to warn",
            "location": { "file": "foundry.toml", "line": 6, "base": false }
        })
    );
    assert_eq!(value["changes"][1]["kind"], "parameter-changed");
    assert_eq!(value["changes"][2]["kind"], "exception-added");
    assert_eq!(value["changes"][3]["location"]["base"], true);
    assert_eq!(value["notes"].as_array().map(Vec::len), Some(1));
    assert_eq!(value["errors"], json!([]));

    let error = PolicyDiff::error(vec![config_error(None, "bad", None)]);
    let value = parse(&text(|out| json::write_policy_diff(&error, out)));
    assert_eq!(
        value,
        json!({
            "schema-version": 1, "status": "error", "changes": [], "notes": [],
            "errors": [{
                "file": "foundry.toml", "line": 6, "column": 1, "key": null,
                "message": "bad", "help": null
            }]
        })
    );
}
