use super::Validator;
use crate::config::CONFIG_FILE;
use crate::config::error::{ConfigError, KeyPath, line_column};
use crate::config::tree::{Entry, Kind, Node};

impl Validator<'_, '_> {
    /// The entries of a table, or none after reporting that `node` is not a table.
    pub(super) fn table<'n>(&mut self, node: &'n Node, path: &KeyPath) -> &'n [Entry] {
        node.as_table().unwrap_or_else(|| {
            let message = format!("`{path}` must be a table, found {}", a(node.type_name()));
            self.error(node.pos, Some(path), message, None);
            &[]
        })
    }

    /// The index, position and entries of each table in an array of tables. Reports a
    /// value that is not an array, and each element that is not a table.
    pub(super) fn array_of_tables<'n>(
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

    /// Picks the `known` keys out of a table and reports every other key.
    pub(super) fn fields<'n, const N: usize>(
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

    pub(super) fn required<'n>(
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

    pub(super) fn string<'n>(&mut self, entry: &'n Entry, table_path: &KeyPath) -> Option<&'n str> {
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

    pub(super) fn unknown_key(
        &mut self,
        entry: &Entry,
        path: &KeyPath,
        what: &str,
        known: &[&str],
    ) {
        self.error(
            entry.key_pos,
            Some(path),
            format!("unknown key `{}`", entry.key),
            Some(format!("known {what}: {}", known.join(", "))),
        );
    }

    /// The 1-based line of a byte offset, when known.
    pub(super) fn line(&self, pos: Option<usize>) -> Option<u32> {
        pos.map(|pos| line_column(self.source, pos).0)
    }

    pub(super) fn error(
        &mut self,
        pos: Option<usize>,
        key: Option<&KeyPath>,
        message: impl Into<String>,
        help: Option<String>,
    ) {
        let error = self.config_error(pos, key, message.into(), help);
        self.errors.push(error);
    }

    /// Reports an entry that names something this version of AI-Rust-Foundry does not
    /// know. It is an error for the current file, but a base file skips the entry
    /// (DES-0002 R-010).
    pub(super) fn unknown(
        &mut self,
        pos: Option<usize>,
        key: &KeyPath,
        message: String,
        help: String,
    ) {
        let error = self.config_error(pos, Some(key), message, Some(help));
        self.unknown.push(error);
    }

    fn config_error(
        &self,
        pos: Option<usize>,
        key: Option<&KeyPath>,
        message: String,
        help: Option<String>,
    ) -> ConfigError {
        let (line, column) = pos.map(|pos| line_column(self.source, pos)).unzip();
        ConfigError {
            file: Some(CONFIG_FILE.to_owned()),
            line,
            column,
            key: key.map(ToString::to_string),
            message,
            help,
        }
    }
}

/// A type name with its indefinite article, for example `an integer`.
pub(super) fn a(type_name: &str) -> String {
    let article = if type_name.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    };
    format!("{article} {type_name}")
}
