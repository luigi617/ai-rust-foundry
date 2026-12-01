mod error;
mod exception;
mod tree;
mod validate;

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

pub use error::ConfigError;
pub(crate) use exception::Exception;

use crate::registry::Registry;
use crate::rule::{Level, Params, Rule, RuleId};

/// The name of the policy file in the workspace root.
pub(crate) const CONFIG_FILE: &str = "foundry.toml";

/// A valid configuration for the rules of a [`Registry`].
#[derive(Clone)]
pub struct Config<'r> {
    /// The rules the config was resolved against. `rules` holds one entry for each of
    /// them, in the same order.
    registry: &'r Registry,
    rules: Vec<RuleConfig>,
    exceptions: Vec<Exception>,
}

/// The resolved configuration of one rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RuleConfig {
    /// The rule.
    pub(crate) id: RuleId,
    /// The configured level, or the rule's default level when `[rules]` does not list it
    /// (DES-0001 R-012).
    pub(crate) level: Level,
    /// Every parameter of the rule, with its configured or default value.
    pub(crate) params: Params,
}

impl<'r> Config<'r> {
    /// The default config: every rule at its default level, with default parameters,
    /// and no exceptions (DES-0001 R-005).
    fn default_for(registry: &'r Registry) -> Self {
        Self {
            registry,
            rules: registry.rules().map(default_rule_config).collect(),
            exceptions: Vec::new(),
        }
    }

    /// Loads `<root>/foundry.toml`, or the default config when the root has no entry of
    /// that name. Errors with every config error found; any read error is one of them.
    pub fn load(root: &Path, registry: &'r Registry) -> Result<Self, Vec<ConfigError>> {
        let path = root.join(CONFIG_FILE);
        if let Err(err) = fs::symlink_metadata(&path) {
            if err.kind() == io::ErrorKind::NotFound {
                return Ok(Self::default_for(registry));
            }
        }
        let bytes = fs::read(&path).map_err(|err| {
            vec![ConfigError::in_file(format!(
                "cannot read `{CONFIG_FILE}`: {err}"
            ))]
        })?;
        let source = String::from_utf8(bytes).map_err(|_| {
            vec![ConfigError::in_file(format!(
                "`{CONFIG_FILE}` is not valid UTF-8"
            ))]
        })?;
        Self::parse(&source, registry)
    }

    /// Validates the text of a `foundry.toml` against `registry`.
    /// Errors with every config error found; a TOML syntax error is returned alone.
    pub(crate) fn parse(source: &str, registry: &'r Registry) -> Result<Self, Vec<ConfigError>> {
        validate::validate(source, registry)
    }

    /// Every rule with its resolved level and parameters, in rule-ID order.
    #[cfg(test)]
    pub(crate) fn rules(&self) -> &[RuleConfig] {
        &self.rules
    }

    /// The resolved configuration of a rule.
    #[cfg(test)]
    pub(crate) fn rule(&self, id: RuleId) -> Option<&RuleConfig> {
        self.rules.iter().find(|rule| rule.id == id)
    }

    /// The exceptions, in file order. An exception's index is its position here.
    pub(crate) fn exceptions(&self) -> &[Exception] {
        &self.exceptions
    }

    /// Every rule with its resolved configuration, in rule-ID order.
    pub(crate) fn resolved_rules(&self) -> impl Iterator<Item = (&'r dyn Rule, &RuleConfig)> {
        self.registry.rules().zip(&self.rules)
    }
}

impl fmt::Debug for Config<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The registry is not shown: `rules` already names every rule in it.
        f.debug_struct("Config")
            .field("rules", &self.rules)
            .field("exceptions", &self.exceptions)
            .finish_non_exhaustive()
    }
}

fn default_rule_config(rule: &dyn Rule) -> RuleConfig {
    RuleConfig {
        id: rule.id(),
        level: rule.default_level(),
        params: Params::defaults(rule.params()),
    }
}

#[cfg(test)]
mod tests;
