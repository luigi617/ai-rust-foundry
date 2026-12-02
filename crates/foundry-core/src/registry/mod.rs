use std::error::Error;
use std::fmt;

use crate::comments;
use crate::rule::{Rule, RuleId};

/// The rules a run knows, in rule-ID order. [`Registry::builtin`] holds the shipped rules;
/// tests build their own with [`Registry::new`].
#[derive(Default)]
pub struct Registry {
    rules: Vec<Box<dyn Rule>>,
}

impl Registry {
    /// The rules built into this release of AI-Rust-Foundry: the comment rules of
    /// DES-0003. Their IDs and parameters are checked by the registry tests, not at run
    /// time.
    pub fn builtin() -> Self {
        let mut rules = comments::rules();
        rules.sort_by_key(|rule| rule.id());
        Self { rules }
    }

    /// A registry of the given rules, sorted by ID. Errors on a bad or duplicate rule ID,
    /// or a duplicate parameter or one named `level`.
    pub fn new(mut rules: Vec<Box<dyn Rule>>) -> Result<Self, RegistryError> {
        rules.sort_by_key(|rule| rule.id());
        for rule in &rules {
            let id = rule.id();
            if !id.is_valid() {
                return Err(RegistryError::new(
                    id,
                    "rule IDs must be `group.name`, lowercase",
                ));
            }
            let params = rule.params();
            for (index, param) in params.iter().enumerate() {
                if param.name.is_empty() || param.name == "level" {
                    return Err(RegistryError::new(
                        id,
                        format!("invalid parameter name {:?}", param.name),
                    ));
                }
                if params[..index].iter().any(|p| p.name == param.name) {
                    return Err(RegistryError::new(
                        id,
                        format!("duplicate parameter `{}`", param.name),
                    ));
                }
            }
        }
        if let Some(pair) = rules.windows(2).find(|pair| pair[0].id() == pair[1].id()) {
            return Err(RegistryError::new(pair[0].id(), "duplicate rule ID"));
        }
        Ok(Self { rules })
    }

    /// Every rule, in ascending rule-ID order.
    pub fn rules(&self) -> impl ExactSizeIterator<Item = &dyn Rule> {
        self.rules.iter().map(Box::as_ref)
    }

    /// The rule with the given ID, if the registry has it.
    pub fn find(&self, id: &str) -> Option<&dyn Rule> {
        self.rules().find(|rule| rule.id().as_str() == id)
    }

    /// The IDs of every rule, in ascending order.
    pub fn ids(&self) -> impl ExactSizeIterator<Item = RuleId> {
        self.rules().map(|rule| rule.id())
    }

    /// The help for an unknown rule ID: `known rule IDs: a, b`, or
    /// `known rule IDs: (none)` when the registry is empty.
    pub fn known_ids_help(&self) -> String {
        let ids: Vec<&str> = self.ids().map(RuleId::as_str).collect();
        let list = if ids.is_empty() {
            "(none)".to_owned()
        } else {
            ids.join(", ")
        };
        format!("known rule IDs: {list}")
    }
}

impl fmt::Debug for Registry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.ids()).finish()
    }
}

/// Why a set of rules cannot form a [`Registry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryError {
    /// The rule at fault.
    pub rule: RuleId,
    /// What is wrong with it.
    pub message: String,
}

impl RegistryError {
    fn new(rule: RuleId, message: impl Into<String>) -> Self {
        Self {
            rule,
            message: message.into(),
        }
    }
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "rule `{}`: {}", self.rule, self.message)
    }
}

impl Error for RegistryError {}

#[cfg(test)]
mod tests;
