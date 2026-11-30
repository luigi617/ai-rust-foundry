//! Reporter tests: snapshots of both formats for reports built by the engine with
//! test-only rules (DES-0001 section 5, "Engine tests").

use std::collections::BTreeSet;
use std::ffi::OsStr;

use serde_json::Value;

use super::{color_enabled, human, json};
use crate::config::ConfigError;
use crate::engine::{CheckOptions, Report, check};
use crate::rule::{CheckContext, Finding, Location, Rule, RuleError, RuleOutcome};
use crate::test_support::{Fake, config, fails, fake, finding, finds, passes, run, run_skipping};

fn json_text(report: &Report) -> String {
    let mut out = Vec::new();
    json::write_report(report, &mut out).expect("write to a Vec");
    String::from_utf8(out).expect("UTF-8")
}

fn human_text(report: &Report, color: bool) -> String {
    let mut out = Vec::new();
    human::write_report(report, color, &mut out).expect("write to a Vec");
    String::from_utf8(out).expect("UTF-8")
}

fn config_errors_json(errors: &[ConfigError]) -> String {
    let mut out = Vec::new();
    json::write_config_errors(errors, &mut out).expect("write to a Vec");
    String::from_utf8(out).expect("UTF-8")
}

fn config_errors_human(errors: &[ConfigError], color: bool) -> String {
    let mut out = Vec::new();
    human::write_config_errors(errors, color, &mut out).expect("write to a Vec");
    String::from_utf8(out).expect("UTF-8")
}

/// Parses the output as exactly one JSON value: trailing content is an error.
fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|err| panic!("not one JSON document: {err}"))
}

fn arch() -> Result<RuleOutcome, RuleError> {
    finds(vec![
        Finding {
            help: Some(
                "move the code that needs `my-infra` into an adapter crate, or remove the \
                 dependency"
                    .to_owned(),
            ),
            ..finding(
                "crate `my-domain` depends on `my-infra`, denied by boundary `my-domain`",
                "crates/domain/Cargo.toml",
                14,
            )
        },
        finding(
            "crate `legacy` depends on `my-infra`",
            "crates/legacy/Cargo.toml",
            9,
        ),
    ])
}

fn failing_tests() -> Result<RuleOutcome, RuleError> {
    finds(vec![Finding {
        message: "`cargo test` failed".to_owned(),
        location: None,
        help: Some("run `cargo test` and fix the failing tests".to_owned()),
        output: Some("test a ... FAILED\n\nfailures:\n    a".to_owned()),
    }])
}

static ARCH: Fake = fake("arch.crate-dependency", arch);
static INTEGRITY: Fake = fake("integrity.policy-weakening", passes);
static CLIPPY: Fake = fake("tool.clippy", || {
    fails(
        "could not run `cargo clippy`: no such command",
        Some("Install it with `rustup component add clippy`."),
    )
});
static FMT: Fake = fake("tool.fmt", passes);
static TEST: Fake = fake("tool.test", failing_tests);
static DESIGN_RULES: [&dyn Rule; 5] = [&ARCH, &INTEGRITY, &CLIPPY, &FMT, &TEST];

const DESIGN_CONFIG: &str = r#"
[rules]
"tool.test" = "warn"

[[exceptions]]
rule = "arch.crate-dependency"
path = "crates/legacy/**"
reason = "Migration tracked in #12"
"#;

/// The report of the DES-0001 section 3.2.4 example: a `deny` failure with one excepted
/// diagnostic, a `deny` error with help, two passes and a `warn` failure with output.
fn design_report() -> Report {
    run(&DESIGN_RULES, DESIGN_CONFIG)
}

// DES-0001 T-026 (R-061), T-040 (R-034), R-041, R-050 and R-058: the human layout of
// DES-0001 section 3.2.4, with results in rule-ID order.
#[test]
fn human_report_follows_the_design_layout() {
    let expected = "\
FAIL   arch.crate-dependency       (deny)  1 violation, 1 excepted
  deny: crate `my-domain` depends on `my-infra`, denied by boundary `my-domain`
    --> crates/domain/Cargo.toml:14
    help: move the code that needs `my-infra` into an adapter crate, or remove the dependency
  excepted: crate `legacy` depends on `my-infra`
    --> crates/legacy/Cargo.toml:9
    reason: Migration tracked in #12 (exception #0)
  more: cargo foundry explain arch.crate-dependency
PASS   integrity.policy-weakening  (deny)
ERROR  tool.clippy                 (deny)  could not run `cargo clippy`: no such command
  help: Install it with `rustup component add clippy`.
  more: cargo foundry explain tool.clippy
PASS   tool.fmt                    (deny)
FAIL   tool.test                   (warn)  1 violation
  warn: `cargo test` failed
    help: run `cargo test` and fix the failing tests
    test a ... FAILED

    failures:
        a
  more: cargo foundry explain tool.test
disabled: (none)

Result: FAILED. deny: 1 failed, 1 error. warn: 1 failed.
";
    assert_eq!(human_text(&design_report(), false), expected);
}

// DES-0001 T-030: R-051, R-052, R-053. The JSON document of DES-0001 section 3.2.4.
#[test]
fn json_report_has_the_design_fields() {
    let expected = r#"{
  "schema-version": 1,
  "status": "failed",
  "summary": {
    "passed": 2,
    "failed": 2,
    "error": 1,
    "not-run": 0
  },
  "results": [
    {
      "rule": "arch.crate-dependency",
      "level": "deny",
      "status": "failed",
      "error": null,
      "error-help": null,
      "notes": [],
      "diagnostics": [
        {
          "rule": "arch.crate-dependency",
          "level": "deny",
          "message": "crate `my-domain` depends on `my-infra`, denied by boundary `my-domain`",
          "location": {
            "file": "crates/domain/Cargo.toml",
            "line": 14
          },
          "help": "move the code that needs `my-infra` into an adapter crate, or remove the dependency",
          "output": null,
          "excepted": null
        },
        {
          "rule": "arch.crate-dependency",
          "level": "deny",
          "message": "crate `legacy` depends on `my-infra`",
          "location": {
            "file": "crates/legacy/Cargo.toml",
            "line": 9
          },
          "help": null,
          "output": null,
          "excepted": {
            "reason": "Migration tracked in #12",
            "index": 0
          }
        }
      ]
    },
    {
      "rule": "integrity.policy-weakening",
      "level": "deny",
      "status": "passed",
      "error": null,
      "error-help": null,
      "notes": [],
      "diagnostics": []
    },
    {
      "rule": "tool.clippy",
      "level": "deny",
      "status": "error",
      "error": "could not run `cargo clippy`: no such command",
      "error-help": "Install it with `rustup component add clippy`.",
      "notes": [],
      "diagnostics": []
    },
    {
      "rule": "tool.fmt",
      "level": "deny",
      "status": "passed",
      "error": null,
      "error-help": null,
      "notes": [],
      "diagnostics": []
    },
    {
      "rule": "tool.test",
      "level": "warn",
      "status": "failed",
      "error": null,
      "error-help": null,
      "notes": [],
      "diagnostics": [
        {
          "rule": "tool.test",
          "level": "warn",
          "message": "`cargo test` failed",
          "location": null,
          "help": "run `cargo test` and fix the failing tests",
          "output": "test a ... FAILED\n\nfailures:\n    a",
          "excepted": null
        }
      ]
    }
  ],
  "disabled": [],
  "disabled-notes": [],
  "unused-exceptions": []
}
"#;
    let text = json_text(&design_report());
    assert_eq!(text, expected);
    assert_eq!(parse(&text)["schema-version"], 1);
}

fn config_error(key: Option<&str>, message: &str, help: Option<&str>) -> ConfigError {
    ConfigError {
        file: Some("foundry.toml".to_owned()),
        line: Some(6),
        column: Some(1),
        key: key.map(str::to_owned),
        message: message.to_owned(),
        help: help.map(str::to_owned),
    }
}

fn no_workspace() -> ConfigError {
    ConfigError {
        file: None,
        line: None,
        column: None,
        key: None,
        message: "no Cargo workspace found\ncould not find `Cargo.toml`".to_owned(),
        help: None,
    }
}

// DES-0001 T-017 and T-003 at library level: R-051, R-052, R-053. The config-error
// document has no `results`, and an error without a position or key has nulls.
#[test]
fn config_errors_json_has_the_design_fields() {
    let errors = [
        config_error(
            Some(r#"rules."tool.fmtt""#),
            "unknown rule ID `tool.fmtt`",
            Some("known rule IDs: arch.crate-dependency, tool.fmt"),
        ),
        no_workspace(),
    ];
    let expected = r#"{
  "schema-version": 1,
  "status": "config-error",
  "errors": [
    {
      "file": "foundry.toml",
      "line": 6,
      "column": 1,
      "key": "rules.\"tool.fmtt\"",
      "message": "unknown rule ID `tool.fmtt`",
      "help": "known rule IDs: arch.crate-dependency, tool.fmt"
    },
    {
      "file": null,
      "line": null,
      "column": null,
      "key": null,
      "message": "no Cargo workspace found\ncould not find `Cargo.toml`",
      "help": null
    }
  ]
}
"#;
    let text = config_errors_json(&errors);
    assert_eq!(text, expected);
    assert!(parse(&text).get("results").is_none());
}

#[test]
fn config_errors_human_show_location_key_and_help() {
    let errors = [
        config_error(
            Some(r#"rules."tool.fmtt""#),
            "unknown rule ID `tool.fmtt`",
            Some("known rule IDs: arch.crate-dependency, tool.fmt"),
        ),
        ConfigError {
            line: None,
            column: None,
            ..config_error(None, "`foundry.toml` not found in the workspace root", None)
        },
        no_workspace(),
    ];
    let expected = "\
error: unknown rule ID `tool.fmtt`
  --> foundry.toml:6:1
  key: rules.\"tool.fmtt\"
  help: known rule IDs: arch.crate-dependency, tool.fmt
error: `foundry.toml` not found in the workspace root
  --> foundry.toml
error: no Cargo workspace found
  could not find `Cargo.toml`

Result: CONFIG ERROR. 3 errors.
";
    assert_eq!(config_errors_human(&errors, false), expected);
    assert_eq!(
        config_errors_human(&errors[..1], true),
        "\x1b[31merror\x1b[0m: unknown rule ID `tool.fmtt`
  --> foundry.toml:6:1
  key: rules.\"tool.fmtt\"
  help: known rule IDs: arch.crate-dependency, tool.fmt

Result: \x1b[31mCONFIG ERROR\x1b[0m. 1 error.
"
    );
}

// DES-0001 T-022: R-035, R-036. A skipped rule is not shown or counted as passed.
#[test]
fn not_run_result_is_not_shown_as_passed() {
    static A: Fake = fake("t.a", passes);
    static B: Fake = fake("t.b", passes);
    static RULES: [&dyn Rule; 2] = [&A, &B];
    let report = run_skipping(&RULES, "", &["t.b"]);
    assert_eq!(
        human_text(&report, false),
        "\
PASS   t.a  (deny)
SKIP   t.b  (deny)  not run
  more: cargo foundry explain t.b
disabled: (none)

Result: INCOMPLETE. deny: 1 not run.
"
    );
    let value = parse(&json_text(&report));
    assert_eq!(value["status"], "incomplete");
    assert_eq!(value["summary"]["passed"], 1);
    assert_eq!(value["summary"]["not-run"], 1);
    assert_eq!(value["results"][1]["status"], "not-run");
    assert_eq!(value["results"][1]["error"], Value::Null);
    assert_eq!(value["results"][1]["diagnostics"], serde_json::json!([]));
}

// DES-0001 T-035: R-037. Notes are shown in both formats and the rule passes.
#[test]
fn notes_are_shown_in_both_formats() {
    static A: Fake = fake("t.a", || {
        Ok(RuleOutcome {
            notes: vec!["`foundry.toml` does not exist at `origin/main`".to_owned()],
            ..RuleOutcome::default()
        })
    });
    static RULES: [&dyn Rule; 1] = [&A];
    let report = run(&RULES, "");
    assert_eq!(
        human_text(&report, false),
        "\
PASS   t.a  (deny)
  note: `foundry.toml` does not exist at `origin/main`
disabled: (none)

Result: PASSED.
"
    );
    let value = parse(&json_text(&report));
    assert_eq!(value["status"], "passed");
    assert_eq!(
        value["results"][0]["notes"],
        serde_json::json!(["`foundry.toml` does not exist at `origin/main`"])
    );
}

// DES-0001 T-040: R-034. `error-help` is the rule's help or null, and human output
// prints `help:` under the first `ERROR` line only.
#[test]
fn error_help_in_both_formats() {
    static A: Fake = fake("t.a", || fails("r", Some("h")));
    static B: Fake = fake("t.b", || fails("r", None));
    static RULES: [&dyn Rule; 2] = [&A, &B];
    let report = run(&RULES, "");
    assert_eq!(
        human_text(&report, false),
        "\
ERROR  t.a  (deny)  r
  help: h
  more: cargo foundry explain t.a
ERROR  t.b  (deny)  r
  more: cargo foundry explain t.b
disabled: (none)

Result: FAILED. deny: 2 errors.
"
    );
    let value = parse(&json_text(&report));
    for (index, help) in [(0, Value::from("h")), (1, Value::Null)] {
        let result = &value["results"][index];
        assert_eq!(result["status"], "error");
        assert_eq!(result["error"], "r");
        assert_eq!(result["error-help"], help);
        assert_eq!(result["diagnostics"], serde_json::json!([]));
    }
}

// DES-0001 T-041: R-058. Diagnostics keep the order the rule returned them.
#[test]
fn diagnostics_keep_the_rule_order_in_both_formats() {
    static A: Fake = fake("t.a", || {
        finds(vec![
            finding("first", "b.toml", 2),
            finding("second", "a.toml", 9),
            finding("third", "a.toml", 1),
        ])
    });
    static RULES: [&dyn Rule; 1] = [&A];
    let report = run(&RULES, "[rules]\n\"t.a\" = \"warn\"\n");
    assert_eq!(
        human_text(&report, false),
        "\
FAIL   t.a  (warn)  3 violations
  warn: first
    --> b.toml:2
  warn: second
    --> a.toml:9
  warn: third
    --> a.toml:1
  more: cargo foundry explain t.a
disabled: (none)

Result: PASSED. warn: 1 failed.
"
    );
    let value = parse(&json_text(&report));
    let locations: Vec<String> = value["results"][0]["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .map(|d| format!("{}:{}", d["location"]["file"], d["location"]["line"]))
        .collect();
    assert_eq!(
        locations,
        [r#""b.toml":2"#, r#""a.toml":9"#, r#""a.toml":1"#]
    );
}

// DES-0001 T-044: R-064, and R-032. Disabled rules and their notices in both formats.
#[test]
fn disabled_rules_and_notices_in_both_formats() {
    static A: Fake = Fake {
        notice: Some("x is disabled"),
        ..fake("t.a", passes)
    };
    static B: Fake = fake("t.b", passes);
    static C: Fake = fake("t.c", passes);
    static RULES: [&dyn Rule; 3] = [&A, &B, &C];
    let report = run(
        &RULES,
        "[rules]\n\"t.a\" = \"allow\"\n\"t.b\" = \"allow\"\n",
    );
    assert_eq!(
        human_text(&report, false),
        "\
PASS   t.c  (deny)
disabled: t.a, t.b
  note: x is disabled

Result: PASSED.
"
    );
    let value = parse(&json_text(&report));
    assert_eq!(value["disabled"], serde_json::json!(["t.a", "t.b"]));
    assert_eq!(
        value["disabled-notes"],
        serde_json::json!(["x is disabled"])
    );
}

// DES-0001 T-027 at library level: R-045. Unused exceptions in both formats, by index.
#[test]
fn unused_exceptions_in_both_formats() {
    static A: Fake = fake("t.a", passes);
    static B: Fake = fake("t.b", passes);
    static RULES: [&dyn Rule; 2] = [&A, &B];
    let report = run(
        &RULES,
        r#"
[rules]
"t.b" = "allow"

[[exceptions]]
rule = "t.a"
path = "crates/old/**"
reason = "Migration done"

[[exceptions]]
rule = "t.b"
path = "**"
reason = "rule is off"
"#,
    );
    assert_eq!(
        human_text(&report, false),
        "\
PASS   t.a  (deny)
disabled: t.b
unused exceptions:
  exception #0: t.a `crates/old/**`
    reason: Migration done
  exception #1: t.b `**`
    reason: rule is off

Result: PASSED.
"
    );
    let value = parse(&json_text(&report));
    assert_eq!(
        value["unused-exceptions"],
        serde_json::json!([
            { "index": 0, "rule": "t.a", "path": "crates/old/**", "reason": "Migration done" },
            { "index": 1, "rule": "t.b", "path": "**", "reason": "rule is off" },
        ])
    );
}

// DES-0001 section 3.2.4: multi-line text stays under its line, and no line ends in
// spaces, even for empty text or text that starts with a blank line.
#[test]
fn multi_line_text_is_indented_under_its_line() {
    static A: Fake = fake("t.a", || {
        fails(
            "could not run `cargo fmt`\nstderr:\nerror: x",
            Some("one\ntwo"),
        )
    });
    static B: Fake = fake("t.b", || {
        finds(vec![Finding {
            message: "first\nsecond".to_owned(),
            location: Some(Location {
                file: "x.rs".to_owned(),
                line: None,
            }),
            help: None,
            output: None,
        }])
    });
    static C: Fake = fake("t.c", || {
        finds(vec![Finding {
            message: "third".to_owned(),
            location: None,
            help: Some(String::new()),
            output: None,
        }])
    });
    static D: Fake = fake("t.d", || fails("could not run", Some("\nafter blank")));
    static RULES: [&dyn Rule; 4] = [&A, &B, &C, &D];
    let text = human_text(&run(&RULES, ""), false);
    assert_eq!(
        text,
        "\
ERROR  t.a  (deny)  could not run `cargo fmt`
  stderr:
  error: x
  help: one
    two
  more: cargo foundry explain t.a
FAIL   t.b  (deny)  1 violation
  deny: first
    second
    --> x.rs
  more: cargo foundry explain t.b
FAIL   t.c  (deny)  1 violation
  deny: third
    help:
  more: cargo foundry explain t.c
ERROR  t.d  (deny)  could not run
  help:
    after blank
  more: cargo foundry explain t.d
disabled: (none)

Result: FAILED. deny: 2 failed, 2 errors.
"
    );
    assert!(text.lines().all(|line| !line.ends_with(' ')));
}

// DES-0001 T-031 at library level: R-055, R-056, R-057, R-058. The same inputs give
// byte-identical output from any workspace path, and color appears only when enabled.
#[test]
fn output_is_deterministic_and_plain_without_color() {
    let config = config(&DESIGN_RULES, DESIGN_CONFIG);
    let options = CheckOptions::default();
    let reports: Vec<Report> = ["/one/workspace", "/another/place/workspace"]
        .into_iter()
        .map(|root| check(&config, &CheckContext::new(root, "cargo"), &options))
        .collect();
    let [first, second] = &reports[..] else {
        unreachable!("two reports")
    };
    assert_eq!(json_text(first), json_text(second));
    assert_eq!(human_text(first, false), human_text(second, false));
    assert!(!human_text(first, false).contains('\x1b'));
    assert!(!json_text(first).contains('\x1b'));

    let colored = human_text(first, true);
    assert!(colored.starts_with("\x1b[31mFAIL\x1b[0m   arch.crate-dependency  "));
    assert!(
        colored
            .ends_with("Result: \x1b[31mFAILED\x1b[0m. deny: 1 failed, 1 error. warn: 1 failed.\n")
    );
}

// DES-0001 R-057: color only when stdout is a terminal and `NO_COLOR` is unset.
#[test]
fn color_needs_a_terminal_and_no_no_color() {
    assert!(color_enabled(true, None));
    assert!(!color_enabled(false, None));
    assert!(!color_enabled(true, Some(OsStr::new("1"))));
    assert!(!color_enabled(true, Some(OsStr::new(""))));
    assert!(!color_enabled(false, Some(OsStr::new("1"))));
}

/// Adds every field path in `value` to `fields`, and every value of a `status` or
/// `level` field to `values`, keyed by its path.
fn collect(
    value: &Value,
    path: &str,
    fields: &mut BTreeSet<String>,
    values: &mut BTreeSet<String>,
) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                let path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                fields.insert(format!("field {path}"));
                if let (Some(text), "status" | "level") = (value.as_str(), key.as_str()) {
                    values.insert(format!("value {path} = {text}"));
                }
                collect(value, &path, fields, values);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect(item, &format!("{path}[]"), fields, values);
            }
        }
        _ => {}
    }
}

// DES-0001 T-037: R-054. Every JSON field and status value the reporters can produce
// matches the checked-in contract. Changing `json-contract.txt` needs a design change.
#[test]
fn json_field_contract_is_unchanged() {
    static A: Fake = fake("t.a", passes);
    static B: Fake = fake("t.b", passes);
    static RULES: [&dyn Rule; 2] = [&A, &B];
    let reports = [
        design_report(),
        run(&RULES, ""),
        run_skipping(&RULES, "", &["t.b"]),
        run(
            &RULES,
            "[rules]\n\"t.a\" = \"allow\"\n\
             [[exceptions]]\nrule = \"t.a\"\npath = \"**\"\nreason = \"r\"\n",
        ),
    ];
    let mut documents: Vec<String> = reports.iter().map(json_text).collect();
    documents.push(config_errors_json(&[config_error(
        Some("schema-version"),
        "m",
        Some("h"),
    )]));

    let mut fields = BTreeSet::new();
    let mut values = BTreeSet::new();
    for document in &documents {
        collect(&parse(document), "", &mut fields, &mut values);
    }
    let actual: Vec<String> = fields.into_iter().chain(values).collect();
    let expected: Vec<&str> = include_str!("json-contract.txt")
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    assert_eq!(actual, expected);
}
