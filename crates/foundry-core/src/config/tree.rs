//! A small, span-keeping view of a parsed TOML document.
//!
//! `toml_edit` has separate types for standard tables, inline tables, arrays of tables and
//! inline arrays. Validation does not care how a value was written, only what it is and
//! where it starts, so the document is first converted into this uniform tree.

use toml_edit::{Item, TableLike, Value};

/// A value and the byte offset where it starts in the source, when known.
#[derive(Debug)]
pub(super) struct Node {
    pub(super) pos: Option<usize>,
    pub(super) kind: Kind,
}

/// What a [`Node`] holds.
#[derive(Debug)]
pub(super) enum Kind {
    /// A table in file order, written as `[header]`, `{ inline }` or with dotted keys.
    Table(Vec<Entry>),
    /// An array, written as `[a, b]` or as `[[header]]` tables.
    Array(Vec<Node>),
    String(String),
    Integer(i64),
    Boolean(bool),
    /// Any other TOML value, by its type name (for example `float`).
    Other(&'static str),
}

/// One key of a table and its value.
#[derive(Debug)]
pub(super) struct Entry {
    pub(super) key: String,
    pub(super) key_pos: Option<usize>,
    pub(super) value: Node,
}

impl Node {
    /// The TOML type name of the value, as shown in config errors.
    pub(super) fn type_name(&self) -> &'static str {
        match &self.kind {
            Kind::Table(_) => "table",
            Kind::Array(_) => "array",
            Kind::String(_) => "string",
            Kind::Integer(_) => "integer",
            Kind::Boolean(_) => "boolean",
            Kind::Other(name) => name,
        }
    }

    /// The entries, if the value is a table.
    pub(super) fn as_table(&self) -> Option<&[Entry]> {
        match &self.kind {
            Kind::Table(entries) => Some(entries),
            _ => None,
        }
    }

    /// The value as text, if it is a string.
    pub(super) fn as_str(&self) -> Option<&str> {
        match &self.kind {
            Kind::String(text) => Some(text),
            _ => None,
        }
    }
}

/// Converts a table that starts at `pos`. Nested tables without a span of their own, such
/// as tables created implicitly by dotted keys, get the position of their key.
pub(super) fn table(table: &dyn TableLike, pos: Option<usize>) -> Node {
    let entries = table
        .iter()
        .filter_map(|(name, _)| table.get_key_value(name))
        .map(|(key, item)| {
            let key_pos = key.span().map(|span| span.start);
            Entry {
                key: key.get().to_owned(),
                key_pos,
                value: item_node(item, key_pos),
            }
        })
        .collect();
    Node {
        pos,
        kind: Kind::Table(entries),
    }
}

fn item_node(item: &Item, fallback: Option<usize>) -> Node {
    match item {
        Item::Value(value) => value_node(value),
        Item::Table(t) => table(t, t.span().map(|span| span.start).or(fallback)),
        Item::ArrayOfTables(array) => Node {
            pos: fallback,
            kind: Kind::Array(
                array
                    .iter()
                    .map(|t| table(t, t.span().map(|span| span.start).or(fallback)))
                    .collect(),
            ),
        },
        Item::None => Node {
            pos: fallback,
            kind: Kind::Other("empty value"),
        },
    }
}

fn value_node(value: &Value) -> Node {
    let pos = value.span().map(|span| span.start);
    let kind = match value {
        Value::String(text) => Kind::String(text.value().clone()),
        Value::Integer(number) => Kind::Integer(*number.value()),
        Value::Boolean(flag) => Kind::Boolean(*flag.value()),
        Value::Float(_) => Kind::Other("float"),
        Value::Datetime(_) => Kind::Other("datetime"),
        Value::Array(array) => Kind::Array(array.iter().map(value_node).collect()),
        Value::InlineTable(t) => return table(t, pos),
    };
    Node { pos, kind }
}
