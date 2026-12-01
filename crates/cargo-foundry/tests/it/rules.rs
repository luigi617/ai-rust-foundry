use std::borrow::Cow;
use std::num::NonZeroU32;

use foundry_core::{
    CheckContext, Explanation, Level, Location, Param, ParamValue, Problem, Registry, Rule,
    RuleError, RuleId, RuleOutcome,
};

/// The file `test.touch` creates in the workspace root when it runs.
pub const MARKER: &str = "rule-ran";

type RunFn = fn(&CheckContext<'_>) -> Result<RuleOutcome, RuleError>;

/// A test-only rule whose `run` is a plain function.
struct TestRule {
    id: &'static str,
    default_level: Level,
    params: Vec<Param>,
    explanation: Explanation,
    run: RunFn,
}

impl Rule for TestRule {
    fn id(&self) -> RuleId {
        RuleId::new(self.id)
    }

    fn default_level(&self) -> Level {
        self.default_level
    }

    fn params(&self) -> &[Param] {
        &self.params
    }

    fn explanation(&self) -> &Explanation {
        &self.explanation
    }

    fn run(&self, ctx: &CheckContext<'_>) -> Result<RuleOutcome, RuleError> {
        (self.run)(ctx)
    }
}

/// A `deny` rule without parameters.
fn rule(id: &'static str, purpose: &'static str, run: RunFn) -> TestRule {
    TestRule {
        id,
        default_level: Level::Deny,
        params: Vec::new(),
        explanation: Explanation {
            purpose,
            fix: "Change the code so the test rule is satisfied.",
            limits: "Checks nothing real; exists only in tests.",
            example: "[rules]\n\"test.pass\" = \"warn\"",
        },
        run,
    }
}

fn param(name: &'static str, default: ParamValue) -> Param {
    Param { name, default }
}

fn string(text: &'static str) -> ParamValue {
    ParamValue::String(Cow::Borrowed(text))
}

fn problems(problems: Vec<Problem>) -> Result<RuleOutcome, RuleError> {
    Ok(RuleOutcome {
        problems,
        notes: Vec::new(),
    })
}

/// Every test-only rule: `test.crash`, `test.fails`, `test.no-file`, `test.note`, `test.off`,
/// `test.params`, `test.pass`, `test.problem` and `test.touch`; each is named for what it does.
fn all_rules() -> Vec<TestRule> {
    vec![
        rule("test.crash", "Crashes.", |_| panic!("test crash")),
        rule("test.fails", "Fails to run.", |_| {
            Err(RuleError {
                reason: "could not run `some-tool`: not installed".to_owned(),
                help: Some("Install `some-tool` and run again.".to_owned()),
            })
        }),
        rule("test.no-file", "Reports a problem without a file.", |_| {
            problems(vec![Problem {
                message: "workspace-wide problem".to_owned(),
                location: None,
                help: None,
                output: None,
            }])
        }),
        rule("test.note", "Adds a note.", |_| {
            Ok(RuleOutcome {
                problems: Vec::new(),
                notes: vec!["test note".to_owned()],
            })
        }),
        TestRule {
            default_level: Level::Allow,
            ..rule("test.off", "Is off by default.", |_| problems(Vec::new()))
        },
        TestRule {
            default_level: Level::Warn,
            params: vec![
                param("limit", ParamValue::Integer(500)),
                param("name", string("main")),
                param("strict", ParamValue::Boolean(false)),
            ],
            ..rule("test.params", "Reports its parameters.", |ctx| {
                let values: Vec<String> = ["limit", "name", "strict"]
                    .into_iter()
                    .filter_map(|name| Some(format!("{name}={}", ctx.params().get(name)?)))
                    .collect();
                Ok(RuleOutcome {
                    problems: Vec::new(),
                    notes: vec![values.join(" ")],
                })
            })
        },
        rule("test.pass", "Passes.", |_| problems(Vec::new())),
        TestRule {
            params: vec![
                param("file", string("crates/legacy/src/lib.rs")),
                param("line", ParamValue::Integer(9)),
            ],
            ..rule("test.problem", "Reports a problem in a file.", |ctx| {
                let params = ctx.params();
                let file = params.get("file").and_then(ParamValue::as_str);
                let line = params.get("line").and_then(ParamValue::as_integer);
                let line = line.and_then(|line| u32::try_from(line).ok());
                problems(vec![Problem {
                    message: "test problem".to_owned(),
                    location: file.map(|file| Location {
                        file: file.to_owned(),
                        line: line.and_then(NonZeroU32::new),
                    }),
                    help: Some("remove the problem".to_owned()),
                    output: None,
                }])
            })
        },
        rule("test.touch", "Leaves a marker file.", |ctx| {
            std::fs::write(ctx.root().join(MARKER), "").map_err(|err| RuleError {
                reason: format!("cannot write the marker: {err}"),
                help: None,
            })?;
            problems(Vec::new())
        }),
    ]
}

/// The IDs of every test-only rule, in ascending order.
pub fn all_ids() -> Vec<&'static str> {
    all_rules().iter().map(|rule| rule.id).collect()
}

/// A registry of the named test-only rules.
pub fn registry(ids: &[&str]) -> Registry {
    let rules: Vec<Box<dyn Rule>> = all_rules()
        .into_iter()
        .filter(|rule| ids.contains(&rule.id))
        .map(|rule| Box::new(rule) as Box<dyn Rule>)
        .collect();
    assert_eq!(rules.len(), ids.len(), "unknown test rule in {ids:?}");
    Registry::new(rules).unwrap_or_else(|err| panic!("invalid test registry: {err}"))
}

/// A registry of every test-only rule.
pub fn all() -> Registry {
    registry(&all_ids())
}
