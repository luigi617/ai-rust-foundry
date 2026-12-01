use std::ffi::OsStr;
use std::path::Path;

mod id;
mod level;
mod outcome;
mod param;

pub use id::RuleId;
pub use level::{EnabledLevel, Level};
pub use outcome::{Location, Problem, RuleError, RuleOutcome};
pub use param::{Param, ParamType, ParamValue, Params};

/// The text printed by `cargo foundry explain`. ID, default level and parameters
/// come from the [`Rule`] itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Explanation {
    /// What the rule checks and why it matters.
    pub purpose: &'static str,
    /// How to fix a problem the rule reports.
    pub fix: &'static str,
    /// What the rule does not check, so a pass is not taken as more than it is.
    pub limits: &'static str,
    /// An example `foundry.toml` excerpt.
    pub example: &'static str,
}

/// What a rule runs against.
#[derive(Debug, Clone, Copy)]
pub struct CheckContext<'a> {
    pub(crate) root: &'a Path,
    pub(crate) cargo: &'a OsStr,
    pub(crate) params: &'a Params,
}

impl<'a> CheckContext<'a> {
    /// The workspace root: the directory that holds the root `Cargo.toml`.
    pub fn root(&self) -> &'a Path {
        self.root
    }

    /// The program to run for every Cargo command (DES-0001 R-002).
    pub fn cargo(&self) -> &'a OsStr {
        self.cargo
    }

    /// The rule's parameters, with configured or default values.
    pub fn params(&self) -> &'a Params {
        self.params
    }
}

/// A built-in check (DES-0001 section 3.2.2, "Rule properties").
pub trait Rule {
    /// The rule's stable ID.
    fn id(&self) -> RuleId;
    /// The level used when `[rules]` does not list the rule (DES-0001 R-012).
    fn default_level(&self) -> Level;
    /// The parameters the rule accepts. The default is none.
    fn params(&self) -> &[Param] {
        &[]
    }
    /// The text printed by `cargo foundry explain`.
    fn explanation(&self) -> &Explanation;
    /// Runs the rule. Errors with a [`RuleError`] when it cannot finish,
    /// for example because a tool cannot start.
    fn run(&self, ctx: &CheckContext<'_>) -> Result<RuleOutcome, RuleError>;
}

#[cfg(test)]
mod tests;
