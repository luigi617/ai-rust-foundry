//! Core library of AI-Native Rust Foundry.
//!
//! This crate holds the rule model, the registry of known rules (DES-0001 section 3.2.3)
//! and the `foundry.toml` config model (DES-0001 section 3.2.2). It will also hold the
//! check engine, diagnostics and reporters. The `cargo-foundry` binary is a thin command line
//! front end over it.

pub mod config;
mod explain;
pub mod registry;
mod rule;
mod rules;

pub use explain::explain;
pub use rule::{
    CheckContext, DocSection, EnabledLevel, Finding, Level, Location, ParamSpec, ParamType,
    ParamValue, Rule, RuleDoc, RuleError, RuleId, RuleOutcome,
};
