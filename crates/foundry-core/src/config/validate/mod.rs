mod exceptions;
mod fields;
mod rules;

use std::collections::BTreeMap;

use super::Config;
use super::error::{ConfigError, KeyPath, line_column};
use super::tree::{self, Entry, Kind, Node};
use crate::registry::Registry;
use fields::a;
use rules::resolve;

const TOP_LEVEL_KEYS: [&str; 3] = ["schema-version", "rules", "exceptions"];

/// Validates `source` against the rules in `registry`.
pub(super) fn validate<'r>(
    source: &str,
    registry: &'r Registry,
) -> Result<Config<'r>, Vec<ConfigError>> {
    let document = toml_edit::Document::parse(source).map_err(|err| {
        let (line, column) = err
            .span()
            .map(|span| line_column(source, span.start))
            .unzip();
        vec![ConfigError {
            line,
            column,
            ..ConfigError::in_file(format!("invalid TOML: {}", err.message().trim_end()))
        }]
    })?;
    let root = tree::table(document.as_table(), None);
    let mut validator = Validator {
        source,
        registry,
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

struct Validator<'s, 'r> {
    source: &'s str,
    registry: &'r Registry,
    errors: Vec<ConfigError>,
}

impl<'r> Validator<'_, 'r> {
    fn document(&mut self, entries: &[Entry]) -> Config<'r> {
        let root = KeyPath::default();
        let mut has_schema_version = false;
        let mut listed = BTreeMap::new();
        let mut exceptions = Vec::new();
        for entry in entries {
            let path = root.key(&entry.key);
            match entry.key.as_str() {
                "schema-version" => {
                    has_schema_version = true;
                    self.schema_version(&entry.value, &path);
                }
                "rules" => listed = self.rules(&entry.value, &path),
                "exceptions" => exceptions = self.exceptions(&entry.value, &path),
                _ => self.unknown_key(entry, &path, "top-level keys", &TOP_LEVEL_KEYS),
            }
        }
        if !has_schema_version {
            self.error(
                None,
                Some(&root.key("schema-version")),
                "`schema-version` is missing",
                Some("add `schema-version = 1` at the top of the file".to_owned()),
            );
        }
        Config {
            registry: self.registry,
            rules: self
                .registry
                .rules()
                .map(|rule| resolve(rule, &listed))
                .collect(),
            exceptions,
        }
    }

    fn schema_version(&mut self, node: &Node, path: &KeyPath) {
        let message = match node.kind {
            Kind::Integer(1) => return,
            Kind::Integer(version) => {
                format!(
                    "unsupported schema-version {version}; this version of Foundry supports only 1"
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
    }
}
