use std::collections::BTreeMap;

use super::Validator;
use super::fields::a;
use crate::config::error::KeyPath;
use crate::config::tree::{Entry, Kind, Node};
use crate::config::{RuleConfig, default_rule_config};
use crate::rule::{Level, Param, ParamType, ParamValue, Rule, RuleId};

const LEVELS_HELP: &str = r#"use one of "allow", "warn" or "deny""#;

/// The valid parts of one `[rules]` entry: its level, when valid, and the parameters
/// given with a value of the right type, each with the line of its value.
#[derive(Default)]
pub(super) struct Listed {
    level: Option<Level>,
    pub(super) level_line: Option<u32>,
    pub(super) params: Vec<(&'static str, ParamValue, Option<u32>)>,
}

impl Validator<'_, '_> {
    pub(super) fn rules(&mut self, node: &Node, path: &KeyPath) -> BTreeMap<RuleId, Listed> {
        let mut listed = BTreeMap::new();
        for entry in self.table(node, path) {
            let entry_path = path.key(&entry.key);
            match self.registry.find(&entry.key) {
                Some(rule) => {
                    listed.insert(rule.id(), self.rule_entry(rule, &entry.value, &entry_path));
                }
                None => {
                    let dotted = self.dotted_rule_id(&entry.key, &entry.value);
                    self.unknown_rule(&entry.key, entry.key_pos, &entry_path, dotted);
                }
            }
        }
        listed
    }

    /// The rule ID an unquoted dotted key such as `example.no-todo = "deny"` was meant to be,
    /// since TOML reads it as a nested table.
    fn dotted_rule_id(&self, key: &str, node: &Node) -> Option<String> {
        node.as_table()?
            .iter()
            .map(|sub| format!("{key}.{}", sub.key))
            .find(|id| self.registry.find(id).is_some())
    }

    fn rule_entry(&mut self, rule: &dyn Rule, node: &Node, path: &KeyPath) -> Listed {
        let mut listed = Listed::default();
        match &node.kind {
            Kind::String(text) => {
                listed.level = self.level(text, node.pos, path);
                listed.level_line = self.line(node.pos);
            }
            Kind::Table(fields) => {
                let mut has_level = false;
                for field in fields {
                    let field_path = path.key(&field.key);
                    if field.key == "level" {
                        has_level = true;
                        listed.level = self.level_field(&field.value, &field_path);
                        listed.level_line = self.line(field.value.pos);
                    } else if let Some(param) = rule.params().iter().find(|p| p.name == field.key) {
                        if let Some(value) = self.param_value(param, &field.value, &field_path) {
                            let line = self.line(field.value.pos);
                            listed.params.push((param.name, value, line));
                        }
                    } else {
                        self.unknown_param(rule, field, &field_path);
                    }
                }
                if !has_level {
                    self.error(
                        node.pos,
                        Some(&path.key("level")),
                        format!("the entry for rule `{}` has no `level`", rule.id()),
                        Some(format!("add `level`: {LEVELS_HELP}")),
                    );
                }
            }
            _ => {
                let message = format!(
                    "a rule entry must be a level string or a table with `level`, found {}",
                    a(node.type_name())
                );
                self.error(node.pos, Some(path), message, Some(LEVELS_HELP.to_owned()));
            }
        }
        listed
    }

    fn level_field(&mut self, node: &Node, path: &KeyPath) -> Option<Level> {
        if let Some(text) = node.as_str() {
            return self.level(text, node.pos, path);
        }
        let message = format!("`level` must be a string, found {}", a(node.type_name()));
        self.error(node.pos, Some(path), message, Some(LEVELS_HELP.to_owned()));
        None
    }

    fn level(&mut self, text: &str, pos: Option<usize>, path: &KeyPath) -> Option<Level> {
        let level = Level::ALL.into_iter().find(|level| level.as_str() == text);
        if level.is_none() {
            self.error(
                pos,
                Some(path),
                format!(
                    r#"invalid level {text:?}; the allowed levels are "allow", "warn" and "deny""#
                ),
                None,
            );
        }
        level
    }

    fn param_value(&mut self, param: &Param, node: &Node, path: &KeyPath) -> Option<ParamValue> {
        match (param.ty(), &node.kind) {
            (ParamType::String, Kind::String(text)) => {
                Some(ParamValue::String(text.clone().into()))
            }
            (ParamType::Integer, Kind::Integer(number)) => Some(ParamValue::Integer(*number)),
            (ParamType::Boolean, Kind::Boolean(flag)) => Some(ParamValue::Boolean(*flag)),
            _ => {
                let message = format!(
                    "parameter `{}` must be {}, found {}",
                    param.name,
                    a(param.ty().as_str()),
                    a(node.type_name())
                );
                self.error(node.pos, Some(path), message, None);
                None
            }
        }
    }

    fn unknown_param(&mut self, rule: &dyn Rule, field: &Entry, path: &KeyPath) {
        let help = if rule.params().is_empty() {
            format!("rule `{}` has no parameters", rule.id())
        } else {
            let names: Vec<&str> = rule.params().iter().map(|p| p.name).collect();
            format!("parameters of rule `{}`: {}", rule.id(), names.join(", "))
        };
        self.unknown(
            field.key_pos,
            path,
            format!("unknown parameter `{}` for rule `{}`", field.key, rule.id()),
            help,
        );
    }
}

/// The configuration of a rule: its listed level, or its default level when it is not
/// listed (DES-0001 R-012), and its default parameters with the listed values applied.
pub(super) fn resolve(rule: &dyn Rule, listed: &BTreeMap<RuleId, Listed>) -> RuleConfig {
    let mut config = default_rule_config(rule);
    if let Some(entry) = listed.get(&rule.id()) {
        config.level = entry.level.unwrap_or(config.level);
        for (name, value, _) in &entry.params {
            config.params.set(name, value.clone());
        }
    }
    config
}
