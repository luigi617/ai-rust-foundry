//! The hand-written walk over `foundry.toml` that collects every config error
//! (DES-0001 section 3.2.2, DES-0002 section 3.2, DES-0004 section 3.2).

use std::collections::{BTreeMap, HashMap};

use super::error::{ConfigError, KeyPath, line_column};
use super::exception::{self, Exception};
use super::pattern::Pattern;
use super::tree::{self, Entry, Kind, Node};
use super::{Boundary, CONFIG_FILE, Config, RuleConfig};
use crate::rule::{Level, ParamSpec, ParamType, ParamValue, Rule, RuleId};

const TOP_LEVEL_KEYS: [&str; 4] = ["schema-version", "rules", "architecture", "exceptions"];
const ARCHITECTURE_KEYS: [&str; 1] = ["boundaries"];
const BOUNDARY_KEYS: [&str; 4] = ["from", "deny", "include-dev", "reason"];
const EXCEPTION_KEYS: [&str; 3] = ["rule", "path", "reason"];
const LEVELS_HELP: &str = r#"use one of "allow", "warn" or "deny""#;

/// Validates `source` against the rules in `registry`, which must be in rule-ID order,
/// accepting the given `schema-version` values.
pub(super) fn validate(
    source: &str,
    registry: &'static [&'static dyn Rule],
    schema_versions: &[i64],
) -> Result<Config, Vec<ConfigError>> {
    let document = toml_edit::Document::parse(source).map_err(|err| {
        let (line, column) = err
            .span()
            .map(|span| line_column(source, span.start))
            .unzip();
        vec![ConfigError {
            file: Some(CONFIG_FILE.to_owned()),
            line,
            column,
            key: None,
            message: format!("invalid TOML: {}", err.message().trim_end()),
            help: None,
        }]
    })?;
    let root = tree::table(document.as_table(), None);
    let mut validator = Validator {
        source,
        registry,
        schema_versions,
        errors: Vec::new(),
    };
    let config = validator.document(root.as_table().unwrap_or_default());
    let mut errors = validator.errors;
    if errors.is_empty() {
        return Ok(config);
    }
    errors.sort_by_key(|error| (error.line.is_none(), error.line, error.column));
    Err(errors)
}

/// A rule entry in `[rules]`, as far as it is valid.
struct Listed {
    /// `None` when the level is missing or invalid; an error was reported.
    level: Option<Level>,
    params: Vec<ListedParam>,
    pos: Option<usize>,
    /// Where the rule's key starts.
    key_pos: Option<usize>,
}

/// A declared parameter given in a rule's table form.
struct ListedParam {
    spec: &'static ParamSpec,
    /// `None` when the value has the wrong type; an error was reported.
    value: Option<ParamValue>,
    pos: Option<usize>,
}

struct Validator<'s> {
    source: &'s str,
    registry: &'static [&'static dyn Rule],
    schema_versions: &'s [i64],
    errors: Vec<ConfigError>,
}

impl Validator<'_> {
    fn document(&mut self, entries: &[Entry]) -> Config {
        let root = KeyPath::default();
        let mut schema_version = None;
        let mut listed = BTreeMap::new();
        let mut boundaries = Vec::new();
        let mut exceptions = Vec::new();
        for entry in entries {
            let path = root.key(&entry.key);
            match entry.key.as_str() {
                "schema-version" => {
                    let version = self.schema_version(&entry.value, &path);
                    schema_version = Some((version, self.line(entry.key_pos)));
                }
                "rules" => listed = self.rules(&entry.value, &path),
                "architecture" => boundaries = self.architecture(&entry.value, &path),
                "exceptions" => exceptions = self.exceptions(&entry.value, &path),
                _ => self.unknown_key(entry, &path, "top-level keys", &TOP_LEVEL_KEYS),
            }
        }
        if schema_version.is_none() {
            self.error(
                None,
                Some(&root.key("schema-version")),
                "`schema-version` is missing",
                Some("add `schema-version = 1` at the top of the file".to_owned()),
            );
        }
        // Without a valid version there are errors, so the placeholder is never used.
        let (version, version_line) = schema_version.unwrap_or_default();
        Config {
            registry: self.registry,
            schema_version: version.unwrap_or_default(),
            schema_version_line: version_line,
            rules: self.resolve(&listed),
            boundaries,
            exceptions,
        }
    }

    /// The schema version, or `None` after reporting why it is not accepted
    /// (DES-0001 R-015).
    fn schema_version(&mut self, node: &Node, path: &KeyPath) -> Option<i64> {
        let message = match node.kind {
            Kind::Integer(version) if self.schema_versions.contains(&version) => {
                return Some(version);
            }
            Kind::Integer(version) => {
                let supported: Vec<String> =
                    self.schema_versions.iter().map(i64::to_string).collect();
                format!(
                    "unsupported schema-version {version}; this version of Foundry supports \
                     only {}",
                    supported.join(", ")
                )
            }
            _ => format!(
                "`schema-version` must be an integer, found {}",
                a(node.type_name())
            ),
        };
        self.error(
            node.pos,
            Some(path),
            message,
            Some("set `schema-version = 1`".to_owned()),
        );
        None
    }

    // DES-0001 R-017 to R-020.
    fn rules(&mut self, node: &Node, path: &KeyPath) -> BTreeMap<RuleId, Listed> {
        let mut listed = BTreeMap::new();
        for entry in self.table(node, path) {
            let entry_path = path.key(&entry.key);
            match self.find_rule(&entry.key) {
                Some(rule) => {
                    listed.insert(rule.id(), self.rule_entry(rule, entry, &entry_path));
                }
                None => {
                    let dotted = self.dotted_rule_id(&entry.key, &entry.value);
                    self.unknown_rule(&entry.key, entry.key_pos, &entry_path, dotted);
                }
            }
        }
        listed
    }

    /// The known rule ID that an unquoted dotted key such as `tool.fmt = "deny"` was
    /// meant to be. TOML reads that key as the nested table `tool = { fmt = "deny" }`.
    fn dotted_rule_id(&self, key: &str, node: &Node) -> Option<String> {
        node.as_table()?
            .iter()
            .map(|sub| format!("{key}.{}", sub.key))
            .find(|id| self.find_rule(id).is_some())
    }

    fn rule_entry(&mut self, rule: &'static dyn Rule, entry: &Entry, path: &KeyPath) -> Listed {
        let node = &entry.value;
        let mut listed = Listed {
            level: None,
            params: Vec::new(),
            pos: node.pos,
            key_pos: entry.key_pos,
        };
        match &node.kind {
            Kind::String(text) => listed.level = self.level(text, node.pos, path),
            Kind::Table(fields) => {
                let mut has_level = false;
                for field in fields {
                    let field_path = path.key(&field.key);
                    if field.key == "level" {
                        has_level = true;
                        listed.level = match field.value.as_str() {
                            Some(text) => self.level(text, field.value.pos, &field_path),
                            None => {
                                let message = format!(
                                    "`level` must be a string, found {}",
                                    a(field.value.type_name())
                                );
                                self.error(
                                    field.value.pos,
                                    Some(&field_path),
                                    message,
                                    Some(LEVELS_HELP.to_owned()),
                                );
                                None
                            }
                        };
                    } else if let Some(spec) = rule.params().iter().find(|p| p.name == field.key) {
                        listed.params.push(ListedParam {
                            spec,
                            value: self.param_value(spec, &field.value, &field_path),
                            pos: field.value.pos,
                        });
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

    fn level(&mut self, text: &str, pos: Option<usize>, path: &KeyPath) -> Option<Level> {
        let level = [Level::Allow, Level::Warn, Level::Deny]
            .into_iter()
            .find(|level| level.as_str() == text);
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

    fn param_value(&mut self, spec: &ParamSpec, node: &Node, path: &KeyPath) -> Option<ParamValue> {
        match (spec.ty, &node.kind) {
            (ParamType::String, Kind::String(text)) => Some(ParamValue::String(text.clone())),
            _ => {
                let message = format!(
                    "parameter `{}` must be {}, found {}",
                    spec.name,
                    a(spec.ty.as_str()),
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
        self.error(
            field.key_pos,
            Some(path),
            format!("unknown parameter `{}` for rule `{}`", field.key, rule.id()),
            Some(help),
        );
    }

    /// Resolves the level of every known rule and checks the parameters of enabled rules
    /// (DES-0001 R-021, R-025; DES-0004 R-007, R-008).
    fn resolve(&mut self, listed: &BTreeMap<RuleId, Listed>) -> Vec<RuleConfig> {
        let rules_path = KeyPath::default().key("rules");
        let mut resolved = Vec::new();
        for &rule in self.registry {
            let id = rule.id();
            let path = rules_path.key(id.as_str());
            let entry = listed.get(&id);
            let level = entry
                .and_then(|entry| entry.level)
                .unwrap_or(rule.default_level());
            // An invalid level was already reported; checking parameters against a
            // guessed level would only add noise.
            let enabled = level != Level::Allow && entry.is_none_or(|entry| entry.level.is_some());
            let given = entry.map_or(&[][..], |entry| &entry.params[..]);
            let mut params = BTreeMap::new();
            for param in given {
                let Some(value) = &param.value else { continue };
                if enabled {
                    if let Err(message) = rule.check_param(param.spec.name, value) {
                        let param_path = path.key(param.spec.name);
                        self.error(param.pos, Some(&param_path), message, None);
                    }
                }
                params.insert(param.spec.name, value.clone());
            }
            if enabled {
                for spec in rule.params().iter().filter(|spec| spec.required) {
                    if given.iter().all(|param| param.spec.name != spec.name) {
                        self.missing_param(rule, level, spec, entry.map(|e| e.pos), &path);
                    }
                }
            }
            let line = entry.and_then(|entry| self.line(entry.key_pos));
            resolved.push(RuleConfig {
                id,
                level,
                params,
                line,
            });
        }
        resolved
    }

    fn missing_param(
        &mut self,
        rule: &dyn Rule,
        level: Level,
        spec: &ParamSpec,
        listed_at: Option<Option<usize>>,
        path: &KeyPath,
    ) {
        let (id, name) = (rule.id(), spec.name);
        let message = match listed_at {
            Some(_) => format!(
                "rule `{id}` is at level \"{level}\" but its required parameter `{name}` is missing"
            ),
            None => format!(
                "rule `{id}` is not listed in [rules], so it runs at its default level \
                 \"{level}\", but its required parameter `{name}` is missing"
            ),
        };
        let help = format!(
            "add `{name}`, for example `\"{id}\" = {{ level = \"{level}\", {name} = ... }}`, \
             or set the rule's level to \"allow\""
        );
        self.error(
            listed_at.flatten(),
            Some(&path.key(name)),
            message,
            Some(help),
        );
    }

    fn architecture(&mut self, node: &Node, path: &KeyPath) -> Vec<Boundary> {
        let mut boundaries = Vec::new();
        for entry in self.table(node, path) {
            let entry_path = path.key(&entry.key);
            if entry.key == "boundaries" {
                boundaries = self.boundaries(&entry.value, &entry_path);
            } else {
                self.unknown_key(
                    entry,
                    &entry_path,
                    "keys in [architecture]",
                    &ARCHITECTURE_KEYS,
                );
            }
        }
        boundaries
    }

    // DES-0002 R-001 to R-006.
    fn boundaries(&mut self, node: &Node, path: &KeyPath) -> Vec<Boundary> {
        let mut boundaries = Vec::new();
        let mut first_with_from: HashMap<&str, usize> = HashMap::new();
        for (index, pos, fields) in self.array_of_tables(node, path) {
            let path = path.index(index);
            let [from, deny, include_dev, reason] =
                self.fields(fields, &path, "keys in a boundary", BOUNDARY_KEYS);

            let from_text = self
                .required(from, pos, &path, "from")
                .and_then(|entry| self.string(entry, &path));
            let from_pattern = from
                .zip(from_text)
                .and_then(|(entry, text)| self.pattern(text, entry.value.pos, &path.key("from")));
            if let Some((entry, text)) = from.zip(from_text) {
                if let Some(&first) = first_with_from.get(text) {
                    self.error(
                        entry.value.pos,
                        Some(&path.key("from")),
                        format!(
                            "boundaries #{} and #{} have the same `from = {text:?}`; each \
                             `from` must be unique",
                            first + 1,
                            index + 1
                        ),
                        Some("merge their `deny` lists into one boundary".to_owned()),
                    );
                } else {
                    first_with_from.insert(text, index);
                }
            }

            let deny = self
                .required(deny, pos, &path, "deny")
                .and_then(|entry| self.deny(&entry.value, &path.key("deny")));

            let include_dev = match include_dev {
                None => Some(false),
                Some(entry) => match entry.value.kind {
                    Kind::Boolean(flag) => Some(flag),
                    _ => {
                        let message = format!(
                            "`include-dev` must be a boolean, found {}",
                            a(entry.value.type_name())
                        );
                        self.error(
                            entry.value.pos,
                            Some(&path.key("include-dev")),
                            message,
                            None,
                        );
                        None
                    }
                },
            };

            let reason = match reason {
                None => Some(None),
                Some(entry) => match self.string(entry, &path) {
                    Some("") => {
                        self.error(
                            entry.value.pos,
                            Some(&path.key("reason")),
                            "`reason` must not be empty",
                            Some("say why the boundary exists, or remove `reason`".to_owned()),
                        );
                        None
                    }
                    Some(text) => Some(Some(text.to_owned())),
                    None => None,
                },
            };

            if let (Some(from), Some(deny), Some(include_dev), Some(reason)) =
                (from_pattern, deny, include_dev, reason)
            {
                boundaries.push(Boundary {
                    from,
                    deny,
                    include_dev,
                    reason,
                    line: self.line(pos),
                });
            }
        }
        boundaries
    }

    fn deny(&mut self, node: &Node, path: &KeyPath) -> Option<Vec<Pattern>> {
        let Kind::Array(items) = &node.kind else {
            let message = format!(
                "`deny` must be an array of strings, found {}",
                a(node.type_name())
            );
            self.error(node.pos, Some(path), message, None);
            return None;
        };
        if items.is_empty() {
            self.error(
                node.pos,
                Some(path),
                "`deny` must not be empty",
                Some("list at least one crate pattern, or remove the boundary".to_owned()),
            );
            return None;
        }
        let mut patterns = Vec::new();
        for (index, item) in items.iter().enumerate() {
            let item_path = path.index(index);
            let pattern = match item.as_str() {
                Some(text) => self.pattern(text, item.pos, &item_path),
                None => {
                    let message = format!(
                        "`deny` entries must be strings, found {}",
                        a(item.type_name())
                    );
                    self.error(item.pos, Some(&item_path), message, None);
                    None
                }
            };
            patterns.extend(pattern);
        }
        (patterns.len() == items.len()).then_some(patterns)
    }

    fn pattern(&mut self, text: &str, pos: Option<usize>, path: &KeyPath) -> Option<Pattern> {
        Pattern::parse(text)
            .map_err(|message| self.error(pos, Some(path), message, None))
            .ok()
    }

    // DES-0001 R-022, R-023, R-063.
    fn exceptions(&mut self, node: &Node, path: &KeyPath) -> Vec<Exception> {
        let mut exceptions = Vec::new();
        for (index, pos, fields) in self.array_of_tables(node, path) {
            let path = path.index(index);
            let [rule, glob, reason] =
                self.fields(fields, &path, "keys in an exception", EXCEPTION_KEYS);

            let rule = self
                .required(rule, pos, &path, "rule")
                .and_then(|entry| Some((entry, self.string(entry, &path)?)))
                .and_then(|(entry, text)| {
                    self.exception_rule(text, entry.value.pos, &path.key("rule"))
                });

            let glob = self
                .required(glob, pos, &path, "path")
                .and_then(|entry| Some((entry, self.string(entry, &path)?)))
                .and_then(|(entry, text)| match exception::compile(text) {
                    Ok(matcher) => Some((text.to_owned(), matcher)),
                    Err(message) => {
                        let help = "write a glob relative to the workspace root, for example \
                                    `crates/legacy/Cargo.toml`";
                        self.error(
                            entry.value.pos,
                            Some(&path.key("path")),
                            message,
                            Some(help.to_owned()),
                        );
                        None
                    }
                });

            let reason = self
                .required(reason, pos, &path, "reason")
                .and_then(|entry| Some((entry, self.string(entry, &path)?)))
                .and_then(|(entry, text)| {
                    if text.trim().is_empty() {
                        self.error(
                            entry.value.pos,
                            Some(&path.key("reason")),
                            "`reason` must not be empty or only whitespace",
                            Some(
                                "say why the exception is needed, for example with a tracking \
                                 issue"
                                    .to_owned(),
                            ),
                        );
                        None
                    } else {
                        Some(text.to_owned())
                    }
                });

            if let (Some(rule), Some((path, matcher)), Some(reason)) = (rule, glob, reason) {
                exceptions.push(Exception {
                    rule,
                    path,
                    reason,
                    line: self.line(pos),
                    matcher,
                });
            }
        }
        exceptions
    }

    fn exception_rule(&mut self, text: &str, pos: Option<usize>, path: &KeyPath) -> Option<RuleId> {
        let Some(rule) = self.find_rule(text) else {
            self.unknown_rule(text, pos, path, None);
            return None;
        };
        let problem = match (rule.has_locations(), rule.accepts_exceptions()) {
            (true, true) => return Some(rule.id()),
            (false, false) => "never produces locations and does not accept exceptions",
            (false, true) => "never produces locations, so an exception for it could never match",
            (true, false) => "does not accept exceptions",
        };
        let help = if rule.has_locations() {
            "remove the exception and fix the code instead".to_owned()
        } else {
            format!(
                "remove the exception; if `{}` must not block, set its level to \"warn\"",
                rule.id()
            )
        };
        self.error(
            pos,
            Some(path),
            format!("rule `{}` {problem}", rule.id()),
            Some(help),
        );
        None
    }

    fn find_rule(&self, id: &str) -> Option<&'static dyn Rule> {
        self.registry
            .iter()
            .copied()
            .find(|rule| rule.id().as_str() == id)
    }

    /// Reports an unknown rule ID. `dotted` is the known ID an unquoted dotted key was
    /// meant to be, if any.
    fn unknown_rule(
        &mut self,
        id: &str,
        pos: Option<usize>,
        path: &KeyPath,
        dotted: Option<String>,
    ) {
        let ids: Vec<&str> = self
            .registry
            .iter()
            .map(|rule| rule.id().as_str())
            .collect();
        let known = format!("known rule IDs: {}", ids.join(", "));
        let help = match dotted {
            Some(dotted) => format!(
                "write `\"{dotted}\" = ...` with quotes; an unquoted dotted key creates a \
                 nested table; {known}"
            ),
            None => known,
        };
        self.error(
            pos,
            Some(path),
            format!("unknown rule ID `{id}`"),
            Some(help),
        );
    }

    /// The entries of a table, or none after reporting that `node` is not a table.
    fn table<'n>(&mut self, node: &'n Node, path: &KeyPath) -> &'n [Entry] {
        node.as_table().unwrap_or_else(|| {
            let message = format!("`{path}` must be a table, found {}", a(node.type_name()));
            self.error(node.pos, Some(path), message, None);
            &[]
        })
    }

    /// The index, position and entries of each table in an array of tables. Reports a
    /// value that is not an array, and each element that is not a table.
    fn array_of_tables<'n>(
        &mut self,
        node: &'n Node,
        path: &KeyPath,
    ) -> Vec<(usize, Option<usize>, &'n [Entry])> {
        let Kind::Array(items) = &node.kind else {
            let message = format!(
                "`{path}` must be an array of tables, found {}",
                a(node.type_name())
            );
            self.error(node.pos, Some(path), message, None);
            return Vec::new();
        };
        let mut tables = Vec::new();
        for (index, item) in items.iter().enumerate() {
            match item.as_table() {
                Some(entries) => tables.push((index, item.pos, entries)),
                None => {
                    let message = format!("must be a table, found {}", a(item.type_name()));
                    self.error(item.pos, Some(&path.index(index)), message, None);
                }
            }
        }
        tables
    }

    /// Picks the `known` keys out of a table and reports every other key (DES-0001 R-016).
    fn fields<'n, const N: usize>(
        &mut self,
        entries: &'n [Entry],
        path: &KeyPath,
        what: &str,
        known: [&str; N],
    ) -> [Option<&'n Entry>; N] {
        let mut found = [None; N];
        for entry in entries {
            match known.iter().position(|key| *key == entry.key) {
                Some(index) => found[index] = Some(entry),
                None => self.unknown_key(entry, &path.key(&entry.key), what, &known),
            }
        }
        found
    }

    fn required<'n>(
        &mut self,
        field: Option<&'n Entry>,
        table_pos: Option<usize>,
        table_path: &KeyPath,
        name: &str,
    ) -> Option<&'n Entry> {
        if field.is_none() {
            self.error(
                table_pos,
                Some(&table_path.key(name)),
                format!("missing required key `{name}`"),
                None,
            );
        }
        field
    }

    fn string<'n>(&mut self, entry: &'n Entry, table_path: &KeyPath) -> Option<&'n str> {
        let text = entry.value.as_str();
        if text.is_none() {
            let message = format!(
                "`{}` must be a string, found {}",
                entry.key,
                a(entry.value.type_name())
            );
            self.error(
                entry.value.pos,
                Some(&table_path.key(&entry.key)),
                message,
                None,
            );
        }
        text
    }

    fn unknown_key(&mut self, entry: &Entry, path: &KeyPath, what: &str, known: &[&str]) {
        self.error(
            entry.key_pos,
            Some(path),
            format!("unknown key `{}`", entry.key),
            Some(format!("known {what}: {}", known.join(", "))),
        );
    }

    fn line(&self, pos: Option<usize>) -> Option<u32> {
        pos.map(|pos| line_column(self.source, pos).0)
    }

    fn error(
        &mut self,
        pos: Option<usize>,
        key: Option<&KeyPath>,
        message: impl Into<String>,
        help: Option<String>,
    ) {
        let (line, column) = pos.map(|pos| line_column(self.source, pos)).unzip();
        self.errors.push(ConfigError {
            file: Some(CONFIG_FILE.to_owned()),
            line,
            column,
            key: key.map(ToString::to_string),
            message: message.into(),
            help,
        });
    }
}

/// A type name with its indefinite article, for example `an integer`.
fn a(type_name: &str) -> String {
    let article = if type_name.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    };
    format!("{article} {type_name}")
}
