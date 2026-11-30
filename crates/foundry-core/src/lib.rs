//! Core library of AI-Native Rust Foundry.
//!
//! This crate holds the rule model, the registry of known rules and the check engine
//! (DES-0001 section 3.2.3), the `foundry.toml` config model (DES-0001 section 3.2.2),
//! and the human and JSON reporters (DES-0001 section 3.2.4). The `cargo-foundry`
//! binary is a thin command line front end over it.

pub mod config;
mod engine;
mod explain;
pub mod registry;
pub mod reporter;
mod rule;
mod rules;
#[cfg(test)]
mod test_support;

pub use engine::{
    CheckOptions, Diagnostic, Excepted, OverallStatus, Report, RuleResult, Status, Summary,
    UnusedException, check,
};
pub use explain::explain;
pub use rule::{
    CheckContext, DocSection, EnabledLevel, Finding, Level, Location, ParamSpec, ParamType,
    ParamValue, Rule, RuleDoc, RuleError, RuleId, RuleOutcome,
};
