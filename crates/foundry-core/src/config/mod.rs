//! Loading and validating `foundry.toml`, schema version 1 (DES-0001 section 3.2.2).
//!
//! The file is parsed into a span-keeping document and then walked by hand, so that every
//! config error is collected in one pass with its position and key path (DES-0001
//! R-028, R-029). Only a file with no errors gives a [`Config`].

mod error;
mod exception;
mod pattern;
mod tree;
mod validate;

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::Path;

pub use error::ConfigError;
pub use exception::Exception;
pub use pattern::Pattern;

use crate::registry;
use crate::rule::{Level, ParamValue, Rule, RuleId};

/// The name of the policy file in the workspace root.
pub const CONFIG_FILE: &str = "foundry.toml";

/// The `foundry.toml` that `cargo foundry init` writes (DES-0001 section 3.2.1). It is
/// valid as written and lists every rule with an explicit level (DES-0001 R-008,
/// R-009; DES-0004 R-027).
pub const INIT_TEMPLATE: &str = include_str!("init-template.toml");

/// The `schema-version` values this version of Foundry accepts (DES-0001 R-015).
const SCHEMA_VERSIONS: [i64; 1] = [1];

/// A valid `foundry.toml`.
#[derive(Clone)]
pub struct Config {
    /// The rules the file was validated against, in rule-ID order. `rules` holds one
    /// entry for each of them, in the same order.
    registry: &'static [&'static dyn Rule],
    schema_version: i64,
    schema_version_line: Option<u32>,
    rules: Vec<RuleConfig>,
    boundaries: Vec<Boundary>,
    exceptions: Vec<Exception>,
}

/// The resolved configuration of one known rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleConfig {
    /// The rule.
    pub id: RuleId,
    /// The configured level, or the rule's default level when `[rules]` does not list it
    /// (DES-0001 R-025).
    pub level: Level,
    /// The parameters given in the rule's table form, by name.
    pub params: BTreeMap<&'static str, ParamValue>,
    /// The 1-based line of the rule's key in `[rules]`, or `None` when the rule is not
    /// listed.
    pub line: Option<u32>,
}

/// A validated `[[architecture.boundaries]]` entry (DES-0002 section 3.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Boundary {
    /// The workspace crates the boundary applies to. Unique across boundaries.
    pub from: Pattern,
    /// The crates that `from` crates must not depend on directly; never empty.
    pub deny: Vec<Pattern>,
    /// Whether dev-dependencies are checked too.
    pub include_dev: bool,
    /// Why the boundary exists; never empty when present.
    pub reason: Option<String>,
    /// The 1-based line of the entry's start, for example its
    /// `[[architecture.boundaries]]` header, when known.
    pub line: Option<u32>,
}

impl Config {
    /// Loads and validates `<root>/foundry.toml`.
    ///
    /// # Errors
    ///
    /// Returns every config error found. A file that is missing, unreadable or not
    /// UTF-8 gives a single error without a position.
    pub fn load(root: &Path) -> Result<Self, Vec<ConfigError>> {
        let bytes = std::fs::read(root.join(CONFIG_FILE)).map_err(|err| {
            let error = if err.kind() == io::ErrorKind::NotFound {
                file_error(
                    format!("`{CONFIG_FILE}` not found in the workspace root"),
                    Some("run `cargo foundry init` to create it".to_owned()),
                )
            } else {
                file_error(format!("cannot read `{CONFIG_FILE}`: {err}"), None)
            };
            vec![error]
        })?;
        let source = String::from_utf8(bytes).map_err(|_| {
            vec![file_error(
                format!("`{CONFIG_FILE}` is not valid UTF-8"),
                None,
            )]
        })?;
        Self::parse(&source)
    }

    /// Validates the text of a `foundry.toml` against the known rules.
    ///
    /// # Errors
    ///
    /// Returns every config error found, ordered by position. A TOML syntax error stops
    /// parsing, so it is returned on its own.
    pub fn parse(source: &str) -> Result<Self, Vec<ConfigError>> {
        validate::validate(source, registry::all(), &SCHEMA_VERSIONS)
    }

    /// The `schema-version` of the file.
    pub fn schema_version(&self) -> i64 {
        self.schema_version
    }

    /// The 1-based line of the `schema-version` key, when known.
    pub fn schema_version_line(&self) -> Option<u32> {
        self.schema_version_line
    }

    /// Every known rule with its resolved level and parameters, in rule-ID order.
    pub fn rules(&self) -> &[RuleConfig] {
        &self.rules
    }

    /// Validates the text of a `foundry.toml` against the given rules, which must be in
    /// rule-ID order. Engine tests use it to run test-only rules.
    #[cfg(test)]
    pub(crate) fn parse_with(
        source: &str,
        registry: &'static [&'static dyn Rule],
    ) -> Result<Self, Vec<ConfigError>> {
        Self::parse_with_versions(source, registry, &SCHEMA_VERSIONS)
    }

    /// Like [`parse_with`](Self::parse_with), but accepting the given `schema-version`
    /// values. Tests use it for comparisons that the MVP schema cannot express.
    #[cfg(test)]
    pub(crate) fn parse_with_versions(
        source: &str,
        registry: &'static [&'static dyn Rule],
        schema_versions: &[i64],
    ) -> Result<Self, Vec<ConfigError>> {
        validate::validate(source, registry, schema_versions)
    }

    /// Every rule the file was validated against, with its resolved configuration, in
    /// rule-ID order.
    pub(crate) fn resolved_rules(&self) -> impl Iterator<Item = (&'static dyn Rule, &RuleConfig)> {
        self.registry.iter().copied().zip(&self.rules)
    }

    /// The resolved configuration of a known rule.
    pub fn rule(&self, id: RuleId) -> Option<&RuleConfig> {
        self.rules.iter().find(|rule| rule.id == id)
    }

    /// The architecture boundaries, in file order.
    pub fn boundaries(&self) -> &[Boundary] {
        &self.boundaries
    }

    /// The exceptions, in file order. An exception's index is its position here.
    pub fn exceptions(&self) -> &[Exception] {
        &self.exceptions
    }
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The registry is not shown: `rules` already names every rule in it.
        f.debug_struct("Config")
            .field("schema_version", &self.schema_version)
            .field("rules", &self.rules)
            .field("boundaries", &self.boundaries)
            .field("exceptions", &self.exceptions)
            .finish_non_exhaustive()
    }
}

fn file_error(message: String, help: Option<String>) -> ConfigError {
    ConfigError {
        file: Some(CONFIG_FILE.to_owned()),
        line: None,
        column: None,
        key: None,
        message,
        help,
    }
}
