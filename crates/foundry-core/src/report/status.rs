/// The status of one rule result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    /// The rule ran and every problem it found is excepted.
    Passed,
    /// The rule ran and at least one problem is not excepted.
    Failed,
    /// The rule could not finish or crashed.
    Error,
    /// The rule was skipped on purpose. Never counted as passed (DES-0001 R-015).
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

/// The status of a whole check run whose config was valid.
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
