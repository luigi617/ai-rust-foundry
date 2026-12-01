mod exceptions;
mod run;
mod status;

use std::borrow::Cow;
use std::num::NonZeroU32;

use crate::report::{Diagnostic, Status};
use crate::rule::{
    EnabledLevel, Location, Param, ParamValue, Problem, RuleError, RuleId, RuleOutcome,
};
use crate::test_support::{
    Fake, fake, finds, ids, problem, result, run, running, workspace_problem,
};

// DES-0001 R-002: rules get the workspace root and the selected cargo.
#[test]
fn rules_see_the_workspace() {
    let rules = vec![running("t.a", |ctx| {
        let text = format!("{} {}", ctx.root().display(), ctx.cargo().to_string_lossy());
        finds(vec![workspace_problem(&text)])
    })];
    let report = run(rules, "");
    assert_eq!(
        result(&report, "t.a").diagnostics()[0].message,
        "/workspace cargo"
    );
}

// DES-0001 section 3.1, step 3: rules run one at a time, in rule-ID order.
#[test]
fn rules_run_in_rule_id_order() {
    use std::sync::Mutex;
    static ORDER: Mutex<Vec<&str>> = Mutex::new(Vec::new());
    fn record(id: &'static str) -> Result<RuleOutcome, RuleError> {
        ORDER
            .lock()
            .map_err(|_| RuleError {
                reason: "poisoned".to_owned(),
                help: None,
            })?
            .push(id);
        Ok(RuleOutcome::default())
    }
    let rules = vec![
        running("t.c", |_| record("t.c")),
        running("t.a", |_| record("t.a")),
        running("t.b", |_| record("t.b")),
    ];
    let report = run(rules, "");
    assert_eq!(ids(report.results()), ["t.a", "t.b", "t.c"]);
    assert_eq!(*ORDER.lock().expect("lock"), ["t.a", "t.b", "t.c"]);
}

// DES-0001 section 3.2.2, "Results": a problem has rule ID, level, message, and
// optional file and line, help and tool output, kept in the order the rule returned.
#[test]
fn diagnostics_carry_every_problem_field_in_rule_order() {
    let rules = vec![running("t.a", |_| {
        finds(vec![
            Problem {
                help: Some("fix it".to_owned()),
                output: Some("tool text".to_owned()),
                ..problem("first", "b.rs", 2)
            },
            problem("second", "a.rs", 9),
        ])
    })];
    let report = run(rules, "[rules]\n\"t.a\" = \"warn\"\n");
    let diagnostics = result(&report, "t.a").diagnostics();
    assert_eq!(
        diagnostics[0],
        Diagnostic {
            rule: RuleId::new("t.a"),
            level: EnabledLevel::Warn,
            message: "first".to_owned(),
            location: Some(Location {
                file: "b.rs".to_owned(),
                line: NonZeroU32::new(2),
            }),
            help: Some("fix it".to_owned()),
            output: Some("tool text".to_owned()),
            excepted: None,
        }
    );
    assert_eq!(diagnostics[1].message, "second");
}

// DES-0001 R-006: a string parameter set in the file replaces its default.
#[test]
fn string_parameters_are_resolved() {
    let rules = vec![Fake {
        params: vec![Param {
            name: "base",
            default: ParamValue::String(Cow::Borrowed("main")),
        }],
        run: |ctx| {
            let base = ctx.params().get("base").and_then(ParamValue::as_str);
            finds(vec![workspace_problem(base.unwrap_or("none"))])
        },
        ..fake("t.a")
    }];
    let report = run(
        rules,
        "[rules]\n\"t.a\" = { level = \"deny\", base = \"dev\" }\n",
    );
    assert_eq!(result(&report, "t.a").diagnostics()[0].message, "dev");
}

// DES-0001 R-020: a problem file that is not root-relative with `/` makes the rule's
// result `error`, so it can never be excepted or misread.
#[test]
fn problem_paths_must_be_root_relative() {
    let bad = [
        "/workspace/crates/app/src/main.rs",
        "",
        "crates\\app\\main.rs",
        "./crates/app/src/main.rs",
        "crates/./app.rs",
        "crates/../app.rs",
        "../app.rs",
        "crates//app.rs",
        "crates/app/",
    ];
    for file in bad {
        let rules = vec![Fake {
            params: vec![Param {
                name: "file",
                default: ParamValue::String(Cow::Owned(file.to_owned())),
            }],
            run: |ctx| {
                let file = ctx.params().get("file").and_then(ParamValue::as_str);
                finds(vec![
                    problem("good", "crates/app/src/main.rs", 1),
                    problem("bad", file.unwrap_or_default(), 1),
                ])
            },
            ..fake("t.a")
        }];
        let report = run(
            rules,
            "[[exceptions]]\nrule = \"t.a\"\npath = \"**\"\nreason = \"everything\"\n",
        );
        let a = result(&report, "t.a");
        assert_eq!(a.status(), Status::Error, "{file:?}");
        assert_eq!(
            a.error().map(|error| error.reason.as_str()),
            Some(
                format!("rule returned a problem path that is not root-relative: `{file}`")
                    .as_str()
            )
        );
        assert!(a.diagnostics().is_empty(), "{file:?}");
    }
    let report = run(
        vec![running("t.a", |_| {
            finds(vec![problem("p", "crates/app/src/main.rs", 1)])
        })],
        "",
    );
    assert_eq!(result(&report, "t.a").status(), Status::Failed);
}
