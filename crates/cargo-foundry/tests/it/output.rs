use std::collections::BTreeSet;

use cargo_foundry::Env;
use predicates::prelude::*;
use serde_json::Value;

use crate::support::{Fixture, Run, run, skipping};
use crate::{policy_diff, rules};

/// The field names of a JSON object, sorted.
fn keys(value: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = value
        .as_object()
        .unwrap_or_else(|| panic!("not an object: {value}"))
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    keys
}

/// A failing check: an error, a failed `warn` rule, an excepted problem, a note, a
/// disabled rule and an unused exception.
fn failing_fixture() -> (Fixture, foundry_core::Registry) {
    let fixture = Fixture::with_config(
        "schema-version = 1\n[rules]\n\"test.no-file\" = \"warn\"\n\n\
         [[exceptions]]\nrule = \"test.problem\"\npath = \"crates/**\"\nreason = \"legacy\"\n\n\
         [[exceptions]]\nrule = \"test.note\"\npath = \"**\"\nreason = \"unused\"\n",
    );
    let registry = rules::registry(&[
        "test.crash",
        "test.no-file",
        "test.note",
        "test.off",
        "test.params",
        "test.problem",
    ]);
    (fixture, registry)
}

// DES-0001 T-020: passing, failing and config-error runs each print one parseable
// document with every field of section 3.2.2; empty fields are `null`, not missing.
#[test]
fn json_runs_print_one_document_with_every_field() {
    let report_keys = [
        "disabled",
        "results",
        "schema-version",
        "status",
        "summary",
        "unused-exceptions",
    ];
    let result_keys = [
        "diagnostics",
        "error",
        "error-help",
        "level",
        "notes",
        "rule",
        "status",
    ];
    let diagnostic_keys = [
        "excepted", "help", "level", "location", "message", "output", "rule",
    ];

    let passing = Fixture::new().check_json(&rules::registry(&["test.pass"]), 0);
    assert_eq!(passing["status"], "passed");
    assert_eq!(keys(&passing), report_keys);
    assert_eq!(
        keys(&passing["summary"]),
        ["error", "failed", "not-run", "passed"]
    );
    assert_eq!(keys(&passing["results"][0]), result_keys);
    assert_eq!(passing["results"][0]["error"], Value::Null);

    let (fixture, registry) = failing_fixture();
    let failing = fixture.check_json(&registry, 1);
    assert_eq!(failing["status"], "failed");
    assert_eq!(keys(&failing), report_keys);
    for result in failing["results"].as_array().expect("results") {
        assert_eq!(keys(result), result_keys);
        for diagnostic in result["diagnostics"].as_array().expect("diagnostics") {
            assert_eq!(keys(diagnostic), diagnostic_keys);
        }
    }
    let no_file = &failing["results"][1]["diagnostics"][0];
    assert_eq!(
        (&no_file["location"], &no_file["output"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(
        keys(&failing["unused-exceptions"][0]),
        ["index", "path", "reason", "rule"]
    );

    let broken = Fixture::with_config("schema-version = 1\ncolor = 1\n");
    let config_error = broken.check_json(&registry, 2);
    assert_eq!(keys(&config_error), ["errors", "schema-version", "status"]);
    assert_eq!(
        keys(&config_error["errors"][0]),
        ["column", "file", "help", "key", "line", "message"]
    );
}

/// Adds every field path in `value` to `out`, prefixed with `kind`, and every value of a
/// field with a fixed set of values. This is the format of `json-contract.txt`.
fn collect(kind: &str, value: &Value, path: &str, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                let path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                out.insert(format!("{kind} field {path}"));
                let fixed = matches!(
                    key.as_str(),
                    "status" | "level" | "default-level" | "type" | "kind"
                );
                if let (Some(text), true) = (value.as_str(), fixed) {
                    out.insert(format!("{kind} value {path} = {text}"));
                }
                collect(kind, value, &path, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect(kind, item, &format!("{path}[]"), out);
            }
        }
        _ => {}
    }
}

// DES-0001 T-021: every field name and status the command prints, over runs that
// produce all of them, matches the checked-in list (R-024). This covers the
// `policy-diff` document too (DES-0002 R-011).
#[test]
fn json_fields_match_the_checked_in_list() {
    let mut out = BTreeSet::new();

    let (fixture, registry) = failing_fixture();
    collect("report", &fixture.check_json(&registry, 1), "", &mut out);
    let passing = Fixture::new().check_json(&rules::registry(&["test.pass"]), 0);
    collect("report", &passing, "", &mut out);
    let fixture = Fixture::new();
    let registry = rules::registry(&["test.pass", "test.touch"]);
    let args = ["check", "--format", "json"];
    let incomplete = run(&registry, &skipping(&["test.touch"]), &fixture.env(), &args);
    collect("report", &incomplete.expect_code(0).json(), "", &mut out);

    let broken = Fixture::with_config("color = 1\n");
    collect(
        "config-error",
        &broken.check_json(&registry, 2),
        "",
        &mut out,
    );

    let all = rules::all();
    for id in rules::all_ids() {
        let run = fixture.run(&all, &["explain", id, "--format", "json"]);
        collect("explain", &run.expect_code(0).json(), "", &mut out);
    }
    let unknown = fixture.run(&all, &["explain", "test.nope", "--format", "json"]);
    collect("config-error", &unknown.expect_code(2).json(), "", &mut out);

    for document in policy_diff::json_documents() {
        collect("policy-diff", &document, "", &mut out);
    }

    let expected: Vec<&str> = include_str!("json-contract.txt")
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    assert_eq!(out.iter().map(String::as_str).collect::<Vec<_>>(), expected);
}

/// `check` in human and JSON form, with stdout piped or a terminal and `NO_COLOR` set or
/// unset.
fn outputs(fixture: &Fixture, registry: &foundry_core::Registry, env: &Env) -> [Run; 2] {
    let options = Default::default();
    [
        run(registry, &options, env, &["check"]),
        run(registry, &options, env, &["check", "--format", "json"]),
    ]
    .map(|run| {
        assert!(!run.stdout.contains(fixture.root().to_str().expect("UTF-8")));
        run
    })
}

// DES-0001 T-022: repeated runs, another path, JSON and piped human output, with
// and without `NO_COLOR`, are byte-identical and uncolored (R-025, R-026).
#[test]
fn same_inputs_give_the_same_bytes_without_color() {
    let (first, registry) = failing_fixture();
    let (second, _) = failing_fixture();
    let expected = outputs(&first, &registry, &first.env());
    assert!(
        !expected[0].stdout.contains('\x1b'),
        "{}",
        expected[0].stdout
    );
    assert_eq!(outputs(&first, &registry, &first.env()), expected);
    assert_eq!(outputs(&second, &registry, &second.env()), expected);
    for (stdout_is_terminal, value) in [(false, "1"), (true, "1"), (true, "")] {
        let no_color = Env {
            no_color: Some(value.into()),
            stdout_is_terminal,
            ..first.env()
        };
        assert_eq!(outputs(&first, &registry, &no_color), expected);
    }

    // Color only on a terminal without `NO_COLOR`; JSON never has it.
    let terminal = Env {
        stdout_is_terminal: true,
        ..first.env()
    };
    let [human, json] = outputs(&first, &registry, &terminal);
    assert!(human.stdout.contains("\x1b["), "{}", human.stdout);
    assert_eq!(json, expected[1]);

    // The real binary writes to a pipe here, so it uses no color either.
    Fixture::new()
        .binary(&["check", "--manifest-path", "Cargo.toml"])
        .assert()
        .success()
        .stdout(predicate::str::contains('\x1b').not());
}

// DES-0001 T-023: in human output each result that did not pass ends with
// `more: cargo foundry explain RULE-ID`; a passed result does not (R-027).
#[test]
fn non_passed_results_end_with_an_explain_hint() {
    let fixture = Fixture::new();
    let registry = rules::registry(&["test.fails", "test.pass", "test.problem", "test.touch"]);
    let run = run(
        &registry,
        &skipping(&["test.touch"]),
        &fixture.env(),
        &["check"],
    );
    let text = run.expect_code(1).stdout;
    let body = text.split("disabled:").next().expect("results");

    let mut blocks: Vec<Vec<&str>> = Vec::new();
    for line in body.lines() {
        match blocks.last_mut() {
            Some(block) if line.starts_with(' ') => block.push(line),
            _ => blocks.push(vec![line]),
        }
    }
    let last_lines: Vec<(&str, &str)> = blocks
        .iter()
        .map(|block| {
            (
                block[0].split_whitespace().nth(1).unwrap_or(""),
                block[block.len() - 1],
            )
        })
        .collect();
    assert_eq!(
        last_lines,
        [
            ("test.fails", "  more: cargo foundry explain test.fails"),
            ("test.pass", "PASS   test.pass     (deny)"),
            ("test.problem", "  more: cargo foundry explain test.problem"),
            ("test.touch", "  more: cargo foundry explain test.touch"),
        ],
        "{text}"
    );
}
