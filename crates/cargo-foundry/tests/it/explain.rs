use serde_json::{Value, json};

use crate::rules;
use crate::support::{Fixture, binary, run};

/// `explain` needs no workspace, so these runs start outside one.
fn explain(args: &[&str]) -> crate::support::Run {
    let fixture = Fixture::new();
    let env = cargo_foundry::Env {
        current_dir: Some(fixture.path("elsewhere")),
        ..fixture.env()
    };
    let mut argv = vec!["explain"];
    argv.extend(args);
    let run = run(&rules::all(), &Default::default(), &env, &argv);
    assert!(fixture.cargo_log().is_empty(), "explain called cargo");
    run
}

// DES-0001 T-006: every rule in human form has its purpose, default level, parameters,
// fix, limits and example, and exits 0.
#[test]
fn human_explanation_has_every_part() {
    let registry = rules::all();
    for rule in registry.rules() {
        let id = rule.id().as_str();
        let run = explain(&[id]).expect_code(0);
        let text = &run.stdout;
        let explanation = rule.explanation();
        assert!(text.starts_with(&format!("{id}\n")), "{text}");
        for part in [
            format!("Purpose:\n  {}\n", explanation.purpose),
            format!("Default level: {}\n", rule.default_level()),
            format!("How to fix:\n  {}\n", explanation.fix),
            format!("Limits:\n  {}\n", explanation.limits),
            "Example:\n  [rules]\n  \"test.pass\" = \"warn\"\n".to_owned(),
        ] {
            assert!(text.contains(&part), "{id}: no {part:?} in\n{text}");
        }
        if rule.params().is_empty() {
            assert!(text.contains("Parameters: none\n"), "{text}");
        }
        for param in rule.params() {
            let line = format!(
                "  {} ({}, default {})\n",
                param.name,
                param.ty(),
                param.default
            );
            assert!(text.contains(&line), "{id}: no {line:?} in\n{text}");
        }
        assert!(run.stderr.is_empty(), "{}", run.stderr);
    }
    let params = explain(&["test.params"]).stdout;
    assert!(
        params.contains(
            "Parameters:\n  limit (integer, default 500)\n  name (string, default \"main\")\n  \
             strict (boolean, default false)\n"
        ),
        "{params}"
    );
}

// DES-0001 T-006: every rule in JSON form is one document with all fields of section
// 3.2.2, and exits 0.
#[test]
fn json_explanation_has_every_field() {
    let registry = rules::all();
    for rule in registry.rules() {
        let id = rule.id().as_str();
        let document = explain(&[id, "--format", "json"]).expect_code(0).json();
        let explanation = rule.explanation();
        let parameters: Vec<Value> = rule
            .params()
            .iter()
            .map(|param| {
                let default: Value = toml_like(&param.default.to_string());
                json!({ "name": param.name, "type": param.ty().as_str(), "default": default })
            })
            .collect();
        assert_eq!(
            document,
            json!({
                "schema-version": 1,
                "rule": id,
                "default-level": rule.default_level().as_str(),
                "parameters": parameters,
                "purpose": explanation.purpose,
                "fix": explanation.fix,
                "limits": explanation.limits,
                "example": explanation.example,
            })
        );
    }
}

/// A parameter default as JSON. The test defaults are integers, booleans and strings
/// without escapes, whose TOML and JSON forms are the same.
fn toml_like(value: &str) -> Value {
    serde_json::from_str(value).unwrap_or_else(|err| panic!("{value}: {err}"))
}

/// The `config-error` document of `explain` with an unknown ID, whose help is `help`.
fn unknown_rule_document(id: &str, help: &str) -> Value {
    json!({
        "schema-version": 1,
        "status": "config-error",
        "errors": [{
            "file": null, "line": null, "column": null, "key": null,
            "message": format!("unknown rule ID `{id}`"),
            "help": help,
        }],
    })
}

// DES-0001 T-006: an unknown ID exits 2 and lists every known ID; in JSON form stdout is
// one `config-error` document that lists them too (R-023).
#[test]
fn unknown_rule_id_lists_every_known_id() {
    let help = format!("known rule IDs: {}", rules::all_ids().join(", "));
    let human = explain(&["test.nope"]).expect_code(2);
    assert!(human.stdout.is_empty(), "{}", human.stdout);
    assert_eq!(
        human.stderr,
        format!("error: unknown rule ID `test.nope`\nhelp: {help}\n")
    );

    let run = explain(&["test.nope", "--format", "json"]).expect_code(2);
    assert_eq!(run.json(), unknown_rule_document("test.nope", &help));
    assert_eq!(run.stderr, human.stderr);
}

// DES-0001 T-006: the shipped binary lists its built-in rules for an unknown ID.
#[test]
fn binary_lists_its_rules_for_an_unknown_id() {
    let help = "known rule IDs: comments.file-header, comments.max-lines";
    binary(&["explain", "example.no-todo"])
        .assert()
        .code(2)
        .stdout("")
        .stderr(format!(
            "error: unknown rule ID `example.no-todo`\nhelp: {help}\n"
        ));
    let output = binary(&["explain", "example.no-todo", "--format", "json"])
        .output()
        .expect("run the binary");
    assert_eq!(output.status.code(), Some(2));
    let document: Value = serde_json::from_slice(&output.stdout).expect("one JSON document");
    assert_eq!(document, unknown_rule_document("example.no-todo", help));
}

// DES-0001 section 3.2 Commands: `explain` needs no workspace, not even a readable
// current directory.
#[test]
fn explain_needs_no_current_directory() {
    let fixture = Fixture::new();
    let env = cargo_foundry::Env {
        current_dir: None,
        ..fixture.env()
    };
    let run = run(
        &rules::all(),
        &Default::default(),
        &env,
        &["explain", "test.pass"],
    );
    assert_eq!(run.expect_code(0).stderr, "");
    assert!(fixture.cargo_log().is_empty(), "explain called cargo");
}
