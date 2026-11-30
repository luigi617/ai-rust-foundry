//! Core library of AI-Native Rust Foundry.
//!
//! This crate holds the rule model and the registry of known rules (DES-0001 section
//! 3.2.3). It will also hold the `foundry.toml` config model, the check engine,
//! diagnostics and reporters. The `cargo-foundry` binary is a thin command line front end
//! over it.

mod explain;
pub mod registry;
mod rule;
mod rules;

pub use explain::explain;
pub use rule::{
    CheckContext, DocSection, EnabledLevel, Finding, Level, Location, ParamSpec, ParamType, Rule,
    RuleDoc, RuleError, RuleId, RuleOutcome,
};
