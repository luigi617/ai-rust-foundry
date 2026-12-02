mod exceptions;
mod fields;
mod rules;

use std::collections::BTreeMap;

use super::error::{ConfigError, KeyPath, line_column};
use super::tree::{self, Entry, Kind, Node};
use super::{Config, Lines};
use crate::registry::Registry;
use fields::a;
use rules::resolve;

const TOP_LEVEL_KEYS: [&str; 3] = ["schema-version", "rules", "exceptions"];

/// Validates `source` against the rules in `registry`.
pub(super) fn validate<'r>(
    source: &str,
    registry: &'r Registry,
) -> Result<Config<'r>, Vec<ConfigError>> {
    let (config, mut errors, unknown) = run(source, registry)?;
    if errors.is_empty() && unknown.is_empty() {
        return Ok(config);
    }
    errors.extend(unknown);
    sort(&mut errors);
    Err(errors)
}

/// Validates `source` like [`validate`], but skips entries that name an unknown rule or
/// an unknown parameter instead of failing (DES-0002 R-010). Returns the config with
/// the error for each skipped entry, or the other errors when there are any.
pub(super) fn validate_known_rules<'r>(
    source: &str,
    registry: &'r Registry,
) -> Result<(Config<'r>, Vec<ConfigError>), Vec<ConfigError>> {
    let (config, errors, mut unknown) = run(source, registry)?;
    if !errors.is_empty() {
        return Err(errors);
    }
    sort(&mut unknown);
    Ok((config, unknown))
}

/// Validates `source` and returns the config, the errors for entries that name an
/// unknown rule or parameter, and every other config error sorted by position. Errors
/// with only a TOML syntax error.
fn run<'r>(
    source: &str,
    registry: &'r Registry,
) -> Result<(Config<'r>, Vec<ConfigError>, Vec<ConfigError>), Vec<ConfigError>> {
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
        unknown: Vec::new(),
    };
    let config = validator.document(root.as_table().unwrap_or_default());
    let mut errors = validator.errors;
    sort(&mut errors);
    Ok((config, errors, validator.unknown))
}

fn sort(errors: &mut [ConfigError]) {
    errors.sort_by_key(|error| (error.line.is_none(), error.line, error.column));
}

struct Validator<'s, 'r> {
    source: &'s str,
    registry: &'r Registry,
    errors: Vec<ConfigError>,
    /// The errors for entries that name an unknown rule or parameter. They are not in
    /// `errors`, since a base file skips them (DES-0002 R-010).
    unknown: Vec<ConfigError>,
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
        let mut lines = Lines::default();
        for (id, entry) in &listed {
            if let Some(line) = entry.level_line {
                lines.levels.insert(*id, line);
            }
            for (name, _, line) in &entry.params {
                if let Some(line) = line {
                    lines.params.insert((*id, *name), *line);
                }
            }
        }
        Config {
            registry: self.registry,
            rules: self
                .registry
                .rules()
                .map(|rule| resolve(rule, &listed))
                .collect(),
            exceptions,
            lines,
        }
    }

    fn schema_version(&mut self, node: &Node, path: &KeyPath) {
        let message = match node.kind {
            Kind::Integer(1) => return,
            Kind::Integer(version) => {
                format!(
                    "unsupported schema-version {version}; this version of AI-Rust-Foundry \
                     supports only 1"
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
