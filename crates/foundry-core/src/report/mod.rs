mod diagnostic;
mod status;

pub use diagnostic::{Diagnostic, Excepted, UnusedException};
pub use status::{OverallStatus, Status, Summary};

use crate::rule::{EnabledLevel, RuleError, RuleId};

/// What happened when the engine handled an enabled rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Execution {
    /// The rule returned problems and notes.
    Finished {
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
    pub(crate) rule: RuleId,
    pub(crate) level: EnabledLevel,
    pub(crate) execution: Execution,
}

impl RuleResult {
    /// The rule.
    pub fn rule(&self) -> RuleId {
        self.rule
    }

    /// The level the rule ran at.
    pub fn level(&self) -> EnabledLevel {
        self.level
    }

    /// The status. A rule that ran is `failed` if and only if at least one of its
    /// diagnostics is not excepted (DES-0001 R-017).
    pub fn status(&self) -> Status {
        match &self.execution {
            Execution::Finished { diagnostics, .. } => {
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
            Execution::Finished { .. } | Execution::NotRun => None,
        }
    }

    /// The rule's notes; empty unless the rule ran.
    pub fn notes(&self) -> &[String] {
        match &self.execution {
            Execution::Finished { notes, .. } => notes,
            Execution::Error(_) | Execution::NotRun => &[],
        }
    }

    /// The diagnostics, active and excepted, in the order the rule returned them; empty
    /// unless the rule ran.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        match &self.execution {
            Execution::Finished { diagnostics, .. } => diagnostics,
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
    pub(crate) results: Vec<RuleResult>,
    pub(crate) disabled: Vec<RuleId>,
    pub(crate) unused_exceptions: Vec<UnusedException>,
}

impl Report {
    /// The overall status; the first matching row of DES-0001 section 3.2.2, "Overall
    /// result and exit code", wins.
    pub fn status(&self) -> OverallStatus {
        if self.results.iter().any(RuleResult::blocks) {
            OverallStatus::Failed
        } else if self.results.iter().any(|r| r.status() == Status::NotRun) {
            OverallStatus::Incomplete
        } else {
            OverallStatus::Passed
        }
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

    /// The exceptions that matched no diagnostic, by index.
    pub fn unused_exceptions(&self) -> &[UnusedException] {
        &self.unused_exceptions
    }
}
