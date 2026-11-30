//! Test-only rules and helpers shared by the engine and reporter tests (DES-0001
//! section 5, "Engine tests").

use crate::config::Config;
use crate::engine::{CheckOptions, Report, RuleResult, check};
use crate::rule::{
    CheckContext, Finding, Level, Location, ParamSpec, Rule, RuleDoc, RuleError, RuleId,
    RuleOutcome,
};

pub(crate) type RunFn = fn() -> Result<RuleOutcome, RuleError>;

/// A test-only rule whose `run` is a plain function.
pub(crate) struct Fake {
    pub(crate) id: &'static str,
    pub(crate) default_level: Level,
    pub(crate) accepts_exceptions: bool,
    pub(crate) notice: Option<&'static str>,
    pub(crate) run: RunFn,
}

pub(crate) const fn fake(id: &'static str, run: RunFn) -> Fake {
    Fake {
        id,
        default_level: Level::Deny,
        accepts_exceptions: true,
        notice: None,
        run,
    }
}

static DOC: RuleDoc = RuleDoc {
    summary: "test rule",
    purpose: "test rule",
    sections: &[],
    fix: "test rule",
    limits: "test rule",
    example: "",
};

impl Rule for Fake {
    fn id(&self) -> RuleId {
        RuleId::new(self.id)
    }

    fn default_level(&self) -> Level {
        self.default_level
    }

    fn params(&self) -> &'static [ParamSpec] {
        &[]
    }

    fn has_locations(&self) -> bool {
        true
    }

    fn accepts_exceptions(&self) -> bool {
        self.accepts_exceptions
    }

    fn disabled_notice(&self) -> Option<&'static str> {
        self.notice
    }

    fn doc(&self) -> &'static RuleDoc {
        &DOC
    }

    fn run(&self, _ctx: &CheckContext, _config: &Config) -> Result<RuleOutcome, RuleError> {
        (self.run)()
    }
}

pub(crate) fn passes() -> Result<RuleOutcome, RuleError> {
    Ok(RuleOutcome::default())
}

pub(crate) fn finds(findings: Vec<Finding>) -> Result<RuleOutcome, RuleError> {
    Ok(RuleOutcome {
        findings,
        ..RuleOutcome::default()
    })
}

pub(crate) fn fails(reason: &str, help: Option<&str>) -> Result<RuleOutcome, RuleError> {
    Err(RuleError {
        reason: reason.to_owned(),
        help: help.map(str::to_owned),
    })
}

pub(crate) fn finding(message: &str, file: &str, line: u32) -> Finding {
    Finding {
        message: message.to_owned(),
        location: Some(Location {
            file: file.to_owned(),
            line: Some(line),
        }),
        help: None,
        output: None,
    }
}

/// One active finding in `crates/legacy/Cargo.toml`.
pub(crate) fn finds_legacy() -> Result<RuleOutcome, RuleError> {
    finds(vec![finding("legacy", "crates/legacy/Cargo.toml", 9)])
}

pub(crate) fn config(registry: &'static [&'static dyn Rule], body: &str) -> Config {
    Config::parse_with(&format!("schema-version = 1\n{body}"), registry)
        .unwrap_or_else(|errors| panic!("invalid test config: {errors:#?}"))
}

pub(crate) fn run_skipping(
    registry: &'static [&'static dyn Rule],
    body: &str,
    skip: &[&'static str],
) -> Report {
    let options = CheckOptions {
        skip: skip.iter().copied().map(RuleId::new).collect(),
    };
    check(
        &config(registry, body),
        &CheckContext::new("/workspace", "cargo"),
        &options,
    )
}

pub(crate) fn run(registry: &'static [&'static dyn Rule], body: &str) -> Report {
    run_skipping(registry, body, &[])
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
