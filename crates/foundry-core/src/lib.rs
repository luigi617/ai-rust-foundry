mod comments;
pub mod config;
mod engine;
mod policy;
mod registry;
mod report;
pub mod reporter;
mod rule;
#[cfg(test)]
mod test_support;

pub use engine::{CheckOptions, Workspace, check};
pub use policy::{Change, ChangeKind, DiffStatus, PolicyDiff};
pub use registry::{Registry, RegistryError};
pub use report::{
    Diagnostic, Excepted, OverallStatus, Report, RuleResult, Status, Summary, UnusedException,
};
pub use rule::{
    CheckContext, EnabledLevel, Explanation, Level, Location, Param, ParamType, ParamValue, Params,
    Problem, Rule, RuleError, RuleId, RuleOutcome,
};
