use std::num::NonZeroU32;

/// Where a problem is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    /// The file, relative to the workspace root with `/` and without `.` or `..`
    /// segments; any other path makes the result `error` (DES-0001 R-020).
    pub file: String,
    /// The line, counted from 1, when known.
    pub line: Option<NonZeroU32>,
}

/// One problem a rule found. The engine adds the rule ID and level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// What is wrong.
    pub message: String,
    /// Where it is. A problem without a file cannot be excepted (DES-0001 R-018).
    pub location: Option<Location>,
    /// How to fix it.
    pub help: Option<String>,
    /// Text from an external tool, as prepared by the rule.
    pub output: Option<String>,
}

/// What a rule that finished returns.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuleOutcome {
    /// The problems found, in the order the rule reports them.
    pub problems: Vec<Problem>,
    /// Information only; notes never change the status (DES-0001 R-016).
    pub notes: Vec<String>,
}

/// Why a rule could not finish. The engine reports it as status `error`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleError {
    /// What went wrong. The engine replaces a blank reason (DES-0001 R-014).
    pub reason: String,
    /// How to fix it, when known, for example an install command.
    pub help: Option<String>,
}
