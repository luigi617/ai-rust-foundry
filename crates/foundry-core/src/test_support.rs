use std::num::NonZeroU32;

use crate::config::Config;
use crate::registry::Registry;
use crate::rule::{
    CheckContext, Explanation, Level, Location, Param, Problem, Rule, RuleError, RuleId,
    RuleOutcome,
};
use crate::{CheckOptions, Report, RuleResult, Workspace, check};

pub(crate) type RunFn = fn(&CheckContext<'_>) -> Result<RuleOutcome, RuleError>;

/// A test-only rule whose `run` is a plain function.
pub(crate) struct Fake {
    pub(crate) id: &'static str,
    pub(crate) default_level: Level,
    pub(crate) params: Vec<Param>,
    pub(crate) run: RunFn,
}

/// A `deny` rule without parameters that passes.
pub(crate) fn fake(id: &'static str) -> Fake {
    Fake {
        id,
        default_level: Level::Deny,
        params: Vec::new(),
        run: |_| passes(),
    }
}

/// A `deny` rule without parameters that runs `run`.
pub(crate) fn running(id: &'static str, run: RunFn) -> Fake {
    Fake { run, ..fake(id) }
}

pub(crate) static EXPLANATION: Explanation = Explanation {
    purpose: "Test purpose.",
    fix: "Test fix.",
    limits: "Test limits.",
    example: "[rules]\n\"t.a\" = \"warn\"",
};

impl Rule for Fake {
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
        &EXPLANATION
    }

    fn run(&self, ctx: &CheckContext<'_>) -> Result<RuleOutcome, RuleError> {
        (self.run)(ctx)
    }
}

pub(crate) fn passes() -> Result<RuleOutcome, RuleError> {
    Ok(RuleOutcome::default())
}

pub(crate) fn finds(problems: Vec<Problem>) -> Result<RuleOutcome, RuleError> {
    Ok(RuleOutcome {
        problems,
        ..RuleOutcome::default()
    })
}

pub(crate) fn fails(reason: &str, help: Option<&str>) -> Result<RuleOutcome, RuleError> {
    Err(RuleError {
        reason: reason.to_owned(),
        help: help.map(str::to_owned),
    })
}

/// A problem at `file:line`.
pub(crate) fn problem(message: &str, file: &str, line: u32) -> Problem {
    Problem {
        message: message.to_owned(),
        location: Some(Location {
            file: file.to_owned(),
            line: NonZeroU32::new(line),
        }),
        help: None,
        output: None,
    }
}

/// A problem without a file.
pub(crate) fn workspace_problem(message: &str) -> Problem {
    Problem {
        message: message.to_owned(),
        location: None,
        help: None,
        output: None,
    }
}

/// One problem in `crates/legacy/src/lib.rs`.
pub(crate) fn finds_legacy(_: &CheckContext<'_>) -> Result<RuleOutcome, RuleError> {
    finds(vec![problem("legacy", "crates/legacy/src/lib.rs", 9)])
}

pub(crate) fn registry(rules: Vec<Fake>) -> Registry {
    let rules = rules
        .into_iter()
        .map(|rule| Box::new(rule) as Box<dyn Rule>)
        .collect();
    Registry::new(rules).unwrap_or_else(|error| panic!("invalid test registry: {error}"))
}

pub(crate) fn config<'r>(registry: &'r Registry, body: &str) -> Config<'r> {
    Config::parse(&format!("schema-version = 1\n{body}"), registry)
        .unwrap_or_else(|errors| panic!("invalid test config: {errors:#?}"))
}

pub(crate) fn workspace() -> Workspace {
    Workspace {
        root: "/workspace".into(),
        cargo: "cargo".into(),
    }
}

pub(crate) fn run_skipping(rules: Vec<Fake>, body: &str, skip: &[&'static str]) -> Report {
    let options = CheckOptions {
        skip: skip.iter().copied().map(RuleId::new).collect(),
    };
    let registry = registry(rules);
    check(&config(&registry, body), &workspace(), &options)
}

pub(crate) fn run(rules: Vec<Fake>, body: &str) -> Report {
    run_skipping(rules, body, &[])
}

pub(crate) fn result<'r>(report: &'r Report, id: &str) -> &'r RuleResult {
    report
        .results()
        .iter()
        .find(|result| result.rule().as_str() == id)
        .unwrap_or_else(|| panic!("no result for {id}"))
}

pub(crate) fn ids(results: &[RuleResult]) -> Vec<&'static str> {
    results
        .iter()
        .map(|result| result.rule().as_str())
        .collect()
}
