use serde_json::{Value, json};

use crate::rules;
use crate::support::Fixture;

/// `test.params` (`limit`, `name`, `strict`) and `test.touch`, which leaves a marker
/// file when it runs.
fn registry() -> foundry_core::Registry {
    rules::registry(&["test.params", "test.touch"])
}

/// Runs `check --format json` on `config` and returns its errors, after asserting that
/// it exits 2 with one `config-error` document and that no rule ran (DES-0001 R-011).
fn config_errors(config: &str) -> Vec<Value> {
    let fixture = Fixture::with_config(config);
    let document = fixture.check_json(&registry(), 2);
    assert_eq!(document["status"], "config-error", "{document:#}");
    assert!(!fixture.root().join(rules::MARKER).exists(), "a rule ran");
    assert_eq!(
        fixture.cargo_log().len(),
        1,
        "only `locate-project` is called"
    );
    document["errors"].as_array().expect("errors").clone()
}

/// The single error of an invalid config.
fn config_error(config: &str) -> Value {
    let mut errors = config_errors(config);
    assert_eq!(errors.len(), 1, "{config}\n{errors:#?}");
    errors.remove(0)
}

const VERSION: &str = "schema-version = 1\n";

/// One config error case: the config, and the key path, line and column, and start of
/// the message of its single error.
struct Case {
    config: String,
    key: Option<&'static str>,
    position: Option<(u32, u32)>,
    message: &'static str,
}

fn case(
    config: String,
    key: Option<&'static str>,
    position: Option<(u32, u32)>,
    message: &'static str,
) -> Case {
    Case {
        config,
        key,
        position,
        message,
    }
}

// DES-0001 T-007: one run per config error case of section 3.2.2. Each exits 2 with
// file, key path, line, column and message (R-008, R-009).
#[test]
fn every_config_error_case_is_rejected_with_its_position() {
    let rules = |entries: &str| format!("{VERSION}[rules]\n{entries}\n");
    let exception = |fields: &str| format!("{VERSION}[[exceptions]]\n{fields}\n");
    let bad_path = |path: &str| {
        exception(&format!(
            "rule = \"test.touch\"\npath = \"{path}\"\nreason = \"r\""
        ))
    };
    let cases = [
        // Invalid TOML.
        case(
            format!("{VERSION}[rules\n"),
            None,
            Some((2, 7)),
            "invalid TOML",
        ),
        // `schema-version` missing, or not `1`.
        case(
            "[rules]\n".to_owned(),
            Some("schema-version"),
            None,
            "`schema-version` is missing",
        ),
        case(
            "schema-version = 2\n".to_owned(),
            Some("schema-version"),
            Some((1, 18)),
            "unsupported schema-version 2",
        ),
        // Unknown key or rule ID.
        case(
            format!("{VERSION}color = true\n"),
            Some("color"),
            Some((2, 1)),
            "unknown key `color`",
        ),
        case(
            rules("\"test.nope\" = \"deny\""),
            Some("rules.\"test.nope\""),
            Some((3, 1)),
            "unknown rule ID `test.nope`",
        ),
        case(
            exception("rule = \"test.nope\"\npath = \"a\"\nreason = \"r\""),
            Some("exceptions[0].rule"),
            Some((3, 8)),
            "unknown rule ID `test.nope`",
        ),
        // Level not `allow`, `warn` or `deny`.
        case(
            rules("\"test.touch\" = \"error\""),
            Some("rules.\"test.touch\""),
            Some((3, 16)),
            "invalid level \"error\"",
        ),
        // Table entry without `level`; unknown or mistyped parameter.
        case(
            rules("\"test.params\" = { limit = 1 }"),
            Some("rules.\"test.params\".level"),
            Some((3, 17)),
            "the entry for rule `test.params` has no `level`",
        ),
        case(
            rules("\"test.params\" = { level = \"warn\", size = 1 }"),
            Some("rules.\"test.params\".size"),
            Some((3, 35)),
            "unknown parameter `size`",
        ),
        case(
            rules("\"test.params\" = { level = \"warn\", limit = \"1\" }"),
            Some("rules.\"test.params\".limit"),
            Some((3, 43)),
            "parameter `limit` must be an integer",
        ),
        // Exception with a missing field.
        case(
            exception("path = \"a\"\nreason = \"r\""),
            Some("exceptions[0].rule"),
            Some((2, 1)),
            "missing required key `rule`",
        ),
        case(
            exception("rule = \"test.touch\"\nreason = \"r\""),
            Some("exceptions[0].path"),
            Some((2, 1)),
            "missing required key `path`",
        ),
        case(
            exception("rule = \"test.touch\"\npath = \"a\""),
            Some("exceptions[0].reason"),
            Some((2, 1)),
            "missing required key `reason`",
        ),
        // Blank reason.
        case(
            exception("rule = \"test.touch\"\npath = \"a\"\nreason = \" \""),
            Some("exceptions[0].reason"),
            Some((5, 10)),
            "`reason` must not be blank",
        ),
        // Bad path: empty, starts with `/` or `./`, contains `..`, invalid glob.
        case(
            bad_path(""),
            Some("exceptions[0].path"),
            Some((4, 8)),
            "`path` must not be empty",
        ),
        case(
            bad_path("/a"),
            Some("exceptions[0].path"),
            Some((4, 8)),
            "invalid glob \"/a\"",
        ),
        case(
            bad_path("./a"),
            Some("exceptions[0].path"),
            Some((4, 8)),
            "invalid glob \"./a\"",
        ),
        case(
            bad_path("a/../b"),
            Some("exceptions[0].path"),
            Some((4, 8)),
            "invalid glob \"a/../b\"",
        ),
        case(
            bad_path("a/[b"),
            Some("exceptions[0].path"),
            Some((4, 8)),
            "invalid glob \"a/[b\"",
        ),
    ];
    for Case {
        config,
        key,
        position,
        message,
    } in cases
    {
        let error = config_error(&config);
        assert_eq!(error["file"], "foundry.toml", "{config}");
        assert_eq!(error["key"], json!(key), "{config}");
        let (line, column) = position.unzip();
        assert_eq!(
            (&error["line"], &error["column"]),
            (&json!(line), &json!(column)),
            "{config}"
        );
        let text = error["message"].as_str().unwrap_or_default();
        assert!(text.starts_with(message), "{config}: {text}");
    }
}

// DES-0001 T-007: in human form a config error shows file, line, column, key and
// message.
#[test]
fn human_config_error_shows_where_it_is() {
    let fixture = Fixture::with_config(&format!("{VERSION}[rules]\n\"test.touch\" = \"error\"\n"));
    let run = fixture.run(&registry(), &["check"]).expect_code(2);
    assert!(
        run.stdout.contains("  --> foundry.toml:3:16\n"),
        "{}",
        run.stdout
    );
    assert!(
        run.stdout.contains("  key: rules.\"test.touch\"\n"),
        "{}",
        run.stdout
    );
    assert!(
        run.stdout.ends_with("Result: CONFIG ERROR. 1 error.\n"),
        "{}",
        run.stdout
    );
    assert!(!fixture.root().join(rules::MARKER).exists(), "a rule ran");
}

// DES-0001 T-008: an unknown rule, a bad level and an exception without a reason are
// all reported in one run (R-010).
#[test]
fn every_error_is_reported_in_one_run() {
    let errors = config_errors(&format!(
        "{VERSION}[rules]\n\"test.nope\" = \"deny\"\n\"test.touch\" = \"on\"\n\n\
         [[exceptions]]\nrule = \"test.touch\"\npath = \"crates/**\"\n"
    ));
    let keys: Vec<&Value> = errors.iter().map(|error| &error["key"]).collect();
    assert_eq!(
        keys,
        [
            &json!("rules.\"test.nope\""),
            &json!("rules.\"test.touch\""),
            &json!("exceptions[0].reason"),
        ]
    );
}

// DES-0001 T-009: a config error plus a rule that would report; JSON. Exit 2,
// `config-error`, and no rule ran (R-011).
#[test]
fn a_config_error_stops_the_run() {
    let errors = config_errors(&format!(
        "{VERSION}[rules]\n\"test.touch\" = \"deny\"\n\"test.params\" = {{ level = \"deny\", strict = 1 }}\n"
    ));
    assert_eq!(errors.len(), 1);
}
