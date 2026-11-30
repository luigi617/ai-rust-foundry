//! The result of a check run (DES-0001 sections 3.2.3 and 3.2.4).
//!
//! A [`Report`] is plain data that the reporters print. Statuses are derived from the
//! data, never stored next to it, so a status cannot disagree with the diagnostics it
//! summarizes.

use crate::rule::{EnabledLevel, Location, RuleError, RuleId};

/// The status of one rule result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    /// The rule completed and every diagnostic is excepted, or it has none.
    Passed,
    /// The rule completed with at least one diagnostic that is not excepted.
    Failed,
    /// The rule could not complete: it returned an error or panicked.
    Error,
    /// The rule was not started because the caller skipped it.
    NotRun,
}

impl Status {
    /// The status as written in reports.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Error => "error",
            Self::NotRun => "not-run",
        }
    }
}

/// The status of a whole check run whose config was valid (DES-0001 section 3.2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OverallStatus {
    /// No `deny` rule failed or errored, and every enabled rule ran.
    Passed,
    /// At least one `deny` rule has status `failed` or `error`.
    Failed,
    /// No `deny` rule failed or errored, but at least one rule did not run.
    Incomplete,
}

impl OverallStatus {
    /// The status as written in reports.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Incomplete => "incomplete",
        }
    }

    /// The process exit code for this status: 1 for `failed`, otherwise 0.
    pub const fn exit_code(self) -> u8 {
        match self {
            Self::Failed => 1,
            Self::Passed | Self::Incomplete => 0,
        }
    }
}

/// The number of rule results with each status. Diagnostics are not counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    /// Results with status `passed`.
    pub passed: usize,
    /// Results with status `failed`.
    pub failed: usize,
    /// Results with status `error`.
    pub error: usize,
    /// Results with status `not-run`.
    pub not_run: usize,
}

/// The exception that a diagnostic matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Excepted {
    /// The exception's reason.
    pub reason: String,
    /// The exception's 0-based position in `[[exceptions]]`.
    pub index: usize,
}

/// A finding, with the rule ID and level the engine added and the exception it matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// The rule that found the problem.
    pub rule: RuleId,
    /// The level of the rule's result.
    pub level: EnabledLevel,
    /// What is wrong.
    pub message: String,
    /// Where it is, relative to the workspace root, when the problem has a place.
    pub location: Option<Location>,
    /// How to fix it.
    pub help: Option<String>,
    /// Text from an external tool, as prepared by the rule.
    pub output: Option<String>,
    /// The first exception, in file order, that matched; `None` when the diagnostic is
    /// active.
    pub excepted: Option<Excepted>,
}

/// An exception that matched no diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnusedException {
    /// The exception's 0-based position in `[[exceptions]]`.
    pub index: usize,
    /// The rule the exception names.
    pub rule: RuleId,
    /// The path glob as written in `foundry.toml`.
    pub path: String,
    /// The exception's reason.
    pub reason: String,
}

/// What happened when the engine handled an enabled rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Execution {
    /// The rule returned an outcome.
    Completed {
        diagnostics: Vec<Diagnostic>,
        notes: Vec<String>,
    },
    /// The rule returned an error or panicked.
    Error(RuleError),
    /// The rule was skipped.
    NotRun,
}

/// The result of one enabled rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleResult {
    pub(super) rule: RuleId,
    pub(super) level: EnabledLevel,
    pub(super) execution: Execution,
}

impl RuleResult {
    /// The rule.
    pub fn rule(&self) -> RuleId {
        self.rule
    }

    /// The level of the result: the resolved level, raised by the rule's level override
    /// when that is stronger.
    pub fn level(&self) -> EnabledLevel {
        self.level
    }

    /// The status. A completed rule is `failed` if and only if at least one of its
    /// diagnostics is not excepted (DES-0001 R-044).
    pub fn status(&self) -> Status {
        match &self.execution {
            Execution::Completed { diagnostics, .. } => {
                if diagnostics.iter().any(|d| d.excepted.is_none()) {
                    Status::Failed
                } else {
                    Status::Passed
                }
            }
            Execution::Error(_) => Status::Error,
            Execution::NotRun => Status::NotRun,
        }
    }

    /// The error, when the status is `error`.
    pub fn error(&self) -> Option<&RuleError> {
        match &self.execution {
            Execution::Error(error) => Some(error),
            Execution::Completed { .. } | Execution::NotRun => None,
        }
    }

    /// The rule's notes; empty unless the rule completed.
    pub fn notes(&self) -> &[String] {
        match &self.execution {
            Execution::Completed { notes, .. } => notes,
            Execution::Error(_) | Execution::NotRun => &[],
        }
    }

    /// The diagnostics, active and excepted, in the order the rule returned them; empty
    /// unless the rule completed.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        match &self.execution {
            Execution::Completed { diagnostics, .. } => diagnostics,
            Execution::Error(_) | Execution::NotRun => &[],
        }
    }

    /// Whether the result fails the check: a `deny` result that failed or errored.
    fn blocks(&self) -> bool {
        self.level == EnabledLevel::Deny && matches!(self.status(), Status::Failed | Status::Error)
    }
}

/// The result of a check run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub(super) results: Vec<RuleResult>,
    pub(super) disabled: Vec<RuleId>,
    pub(super) disabled_notes: Vec<&'static str>,
    pub(super) unused_exceptions: Vec<UnusedException>,
}

impl Report {
    /// The overall status (DES-0001 section 3.2.3, first match wins).
    pub fn status(&self) -> OverallStatus {
        if self.results.iter().any(RuleResult::blocks) {
            OverallStatus::Failed
        } else if self.results.iter().any(|r| r.status() == Status::NotRun) {
            OverallStatus::Incomplete
        } else {
            OverallStatus::Passed
        }
    }

    /// The process exit code for this report: 1 when the check failed, otherwise 0.
    pub fn exit_code(&self) -> u8 {
        self.status().exit_code()
    }

    /// The number of results with each status.
    pub fn summary(&self) -> Summary {
        let mut summary = Summary::default();
        for result in &self.results {
            let count = match result.status() {
                Status::Passed => &mut summary.passed,
                Status::Failed => &mut summary.failed,
                Status::Error => &mut summary.error,
                Status::NotRun => &mut summary.not_run,
            };
            *count += 1;
        }
        summary
    }

    /// One result for each enabled rule, in rule-ID order.
    pub fn results(&self) -> &[RuleResult] {
        &self.results
    }

    /// The rules at level `allow`, in rule-ID order.
    pub fn disabled(&self) -> &[RuleId] {
        &self.disabled
    }

    /// The disabled notices of the rules in [`disabled`](Self::disabled), in rule-ID
    /// order.
    pub fn disabled_notes(&self) -> &[&'static str] {
        &self.disabled_notes
    }

    /// The exceptions that matched no diagnostic, by index.
    pub fn unused_exceptions(&self) -> &[UnusedException] {
        &self.unused_exceptions
    }
}
