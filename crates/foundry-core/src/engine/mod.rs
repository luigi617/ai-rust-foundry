mod exceptions;
mod run;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use crate::config::Config;
use crate::report::{Execution, Report, RuleResult, UnusedException};
use crate::rule::{CheckContext, RuleError, RuleId, RuleOutcome};
use exceptions::diagnose;
use run::run_catching_panics;

/// The workspace a check runs against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    /// The workspace root: the directory that holds the root `Cargo.toml`.
    pub root: PathBuf,
    /// The program to run for every Cargo command (DES-0001 R-002).
    pub cargo: OsString,
}

/// Options for one check run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckOptions {
    /// Enabled rules that are skipped on purpose. They get status `not-run`.
    pub skip: BTreeSet<RuleId>,
}

/// Runs every enabled rule in rule-ID order and reports the results.
/// A rule that errors or panics gets status `error`; the run continues.
pub fn check(config: &Config<'_>, workspace: &Workspace, options: &CheckOptions) -> Report {
    let exceptions = config.exceptions();
    let mut used = vec![false; exceptions.len()];
    let mut results = Vec::new();
    let mut disabled = Vec::new();
    let mut finished = BTreeSet::new();
    for (rule, rule_config) in config.resolved_rules() {
        let id = rule.id();
        let Some(level) = rule_config.level.enabled() else {
            disabled.push(id);
            continue;
        };
        let execution = if options.skip.contains(&id) {
            Execution::NotRun
        } else {
            let ctx = CheckContext {
                root: &workspace.root,
                cargo: &workspace.cargo,
                params: &rule_config.params,
            };
            match run_catching_panics(rule, &ctx).and_then(check_paths) {
                Err(error) => Execution::Error(error),
                Ok(outcome) => {
                    finished.insert(id);
                    Execution::Finished {
                        diagnostics: outcome
                            .problems
                            .into_iter()
                            .map(|problem| diagnose(id, level, problem, exceptions, &mut used))
                            .collect(),
                        notes: outcome.notes,
                    }
                }
            }
        };
        results.push(RuleResult {
            rule: id,
            level,
            execution,
        });
    }
    // Only a rule that finished could have matched its exceptions. An exception of a
    // rule that errored, was skipped or is `allow` is not known to be stale (R-019).
    let unused_exceptions = exceptions
        .iter()
        .zip(&used)
        .enumerate()
        .filter(|(_, (exception, used))| !**used && finished.contains(&exception.rule()))
        .map(|(index, (exception, _))| UnusedException {
            index,
            rule: exception.rule(),
            path: exception.path().to_owned(),
            reason: exception.reason().to_owned(),
        })
        .collect();
    Report {
        results,
        disabled,
        unused_exceptions,
    }
}

/// Errors when a problem's file is not root-relative with `/` (DES-0001 R-020), so a
/// rule cannot report a path that exceptions and readers would misread.
fn check_paths(outcome: RuleOutcome) -> Result<RuleOutcome, RuleError> {
    let bad = outcome
        .problems
        .iter()
        .filter_map(|problem| problem.location.as_ref())
        .find(|location| !is_root_relative(&location.file));
    match bad {
        Some(location) => Err(RuleError {
            reason: format!(
                "rule returned a problem path that is not root-relative: `{}`",
                location.file
            ),
            help: None,
        }),
        None => Ok(outcome),
    }
}

/// Whether `file` is relative, uses `/`, and has no empty, `.` or `..` segment.
fn is_root_relative(file: &str) -> bool {
    !file.contains('\\')
        && Path::new(file)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
        && file
            .split('/')
            .all(|segment| !matches!(segment, "" | "." | ".."))
}
