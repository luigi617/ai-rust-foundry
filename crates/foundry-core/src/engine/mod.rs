//! The check engine (DES-0001 section 3.2.3).
//!
//! The engine runs each enabled rule once, in rule-ID order, turns what the rule returns
//! into a [`RuleResult`], applies exceptions and level overrides, and collects the
//! disabled rules and unused exceptions into a [`Report`].

mod report;
#[cfg(test)]
mod tests;

use std::any::Any;
use std::collections::BTreeSet;
use std::panic::{self, AssertUnwindSafe};

pub use report::{
    Diagnostic, Excepted, OverallStatus, Report, RuleResult, Status, Summary, UnusedException,
};

use crate::config::{Config, Exception};
use crate::rule::{CheckContext, EnabledLevel, Finding, Rule, RuleError, RuleId, RuleOutcome};
use report::Execution;

/// Options for one check run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckOptions {
    /// Enabled rules that are not started. They get status `not-run`.
    pub skip: BTreeSet<RuleId>,
}

/// Runs every enabled rule of a valid config and reports the results.
///
/// Rules run one at a time, in ascending rule-ID order. A rule that returns an error or
/// panics gets status `error`; the panic does not stop the run.
pub fn check(config: &Config, ctx: &CheckContext, options: &CheckOptions) -> Report {
    let exceptions = config.exceptions();
    let mut used = vec![false; exceptions.len()];
    let mut results = Vec::new();
    let mut disabled = Vec::new();
    let mut disabled_notes = Vec::new();
    for (rule, rule_config) in config.resolved_rules() {
        let id = rule.id();
        let Some(level) = rule_config.level.enabled() else {
            disabled.push(id);
            disabled_notes.extend(rule.disabled_notice());
            continue;
        };
        let result = if options.skip.contains(&id) {
            RuleResult {
                rule: id,
                level,
                execution: Execution::NotRun,
            }
        } else {
            run_rule(rule, level, ctx, config, &mut used)
        };
        results.push(result);
    }
    let unused_exceptions = exceptions
        .iter()
        .enumerate()
        .filter(|&(index, _)| !used[index])
        .map(|(index, exception)| UnusedException {
            index,
            rule: exception.rule(),
            path: exception.path().to_owned(),
            reason: exception.reason().to_owned(),
        })
        .collect();
    Report {
        results,
        disabled,
        disabled_notes,
        unused_exceptions,
    }
}

/// Runs one enabled rule and builds its result. `used[i]` is set for every exception
/// `i` that a diagnostic matched.
fn run_rule(
    rule: &dyn Rule,
    level: EnabledLevel,
    ctx: &CheckContext,
    config: &Config,
    used: &mut [bool],
) -> RuleResult {
    let id = rule.id();
    let exceptions = config.exceptions();
    match run_catching_panics(rule, ctx, config) {
        Err(error) => RuleResult {
            rule: id,
            level,
            execution: Execution::Error(error),
        },
        Ok(outcome) => {
            // An override may only raise the level (DES-0001 R-062).
            let level = outcome
                .level_override
                .map_or(level, |raised| raised.max(level));
            let diagnostics = outcome
                .findings
                .into_iter()
                .map(|finding| diagnose(id, level, finding, exceptions, used))
                .collect();
            RuleResult {
                rule: id,
                level,
                execution: Execution::Completed {
                    diagnostics,
                    notes: outcome.notes,
                },
            }
        }
    }
}

/// Calls [`Rule::run`] and turns a panic into an error (DES-0001 R-033).
fn run_catching_panics(
    rule: &dyn Rule,
    ctx: &CheckContext,
    config: &Config,
) -> Result<RuleOutcome, RuleError> {
    match panic::catch_unwind(AssertUnwindSafe(|| rule.run(ctx, config))) {
        Ok(Ok(outcome)) => Ok(outcome),
        Ok(Err(error)) if error.reason.trim().is_empty() => Err(RuleError {
            reason: "rule returned an error without a reason".to_owned(),
            ..error
        }),
        Ok(Err(error)) => Err(error),
        Err(payload) => Err(RuleError {
            reason: panic_reason(payload.as_ref()),
            help: None,
        }),
    }
}

/// `rule panicked: <message>` for a `&str` or `String` payload, otherwise
/// `rule panicked`.
fn panic_reason(payload: &(dyn Any + Send)) -> String {
    let message = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str));
    match message {
        Some(message) => format!("rule panicked: {message}"),
        None => "rule panicked".to_owned(),
    }
}

/// Turns a finding into a diagnostic, excepted by the first matching exception in file
/// order. A finding without a location is never excepted (DES-0001 R-043).
fn diagnose(
    rule: RuleId,
    level: EnabledLevel,
    finding: Finding,
    exceptions: &[Exception],
    used: &mut [bool],
) -> Diagnostic {
    let excepted = finding.location.as_ref().and_then(|location| {
        let (index, exception) = exceptions
            .iter()
            .enumerate()
            .find(|(_, e)| e.rule() == rule && e.matches(&location.file))?;
        used[index] = true;
        Some(Excepted {
            reason: exception.reason().to_owned(),
            index,
        })
    });
    Diagnostic {
        rule,
        level,
        message: finding.message,
        location: finding.location,
        help: finding.help,
        output: finding.output,
        excepted,
    }
}
