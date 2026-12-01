use crate::rule::{EnabledLevel, Location, RuleId};

/// The exception that a diagnostic matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Excepted {
    /// The exception's reason.
    pub reason: String,
    /// The exception's 0-based position in `[[exceptions]]`.
    pub index: usize,
}

/// A problem, with the rule ID and level the engine added and the exception it matched.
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
