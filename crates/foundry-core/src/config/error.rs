//! Config errors and the key path format (DES-0001 section 3.2.2).

use std::fmt;

/// One problem in `foundry.toml` (DES-0001 R-028).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    /// The file the error is in, relative to the workspace root: always `foundry.toml`
    /// for errors found while loading the config.
    pub file: Option<String>,
    /// The 1-based line, when the error has a position.
    pub line: Option<u32>,
    /// The 1-based column in Unicode characters, when the error has a position.
    pub column: Option<u32>,
    /// The key path, for example `rules."tool.fmt".level`, when the error is about a key.
    pub key: Option<String>,
    /// What is wrong.
    pub message: String,
    /// How to fix it, where useful.
    pub help: Option<String>,
}

/// A path to a key in the document, written in the DES-0001 key path format.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct KeyPath(Vec<Segment>);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Segment {
    Key(String),
    Index(usize),
}

impl KeyPath {
    /// The path of `key` inside this path.
    pub(super) fn key(&self, key: &str) -> Self {
        let mut path = self.clone();
        path.0.push(Segment::Key(key.to_owned()));
        path
    }

    /// The path of array element `index` inside this path.
    pub(super) fn index(&self, index: usize) -> Self {
        let mut path = self.clone();
        path.0.push(Segment::Index(index));
        path
    }
}

impl fmt::Display for KeyPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, segment) in self.0.iter().enumerate() {
            match segment {
                Segment::Index(index) => write!(f, "[{index}]")?,
                Segment::Key(key) => {
                    if i > 0 {
                        f.write_str(".")?;
                    }
                    write_key(f, key)?;
                }
            }
        }
        Ok(())
    }
}

/// Writes a key as is when it is made only of `A-Z a-z 0-9 _ -`, and as a TOML basic
/// string otherwise.
fn write_key(f: &mut fmt::Formatter<'_>, key: &str) -> fmt::Result {
    let bare = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if bare {
        return f.write_str(key);
    }
    f.write_str("\"")?;
    for c in key.chars() {
        match c {
            '"' => f.write_str("\\\"")?,
            '\\' => f.write_str("\\\\")?,
            '\u{8}' => f.write_str("\\b")?,
            '\t' => f.write_str("\\t")?,
            '\n' => f.write_str("\\n")?,
            '\u{c}' => f.write_str("\\f")?,
            '\r' => f.write_str("\\r")?,
            c if c.is_control() => write!(f, "\\u{:04X}", u32::from(c))?,
            c => write!(f, "{c}")?,
        }
    }
    f.write_str("\"")
}

/// Converts a byte offset into a 1-based line and a 1-based column counted in Unicode
/// characters.
pub(super) fn line_column(source: &str, offset: usize) -> (u32, u32) {
    let before = source.get(..offset).unwrap_or(source);
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let line = before.matches('\n').count() + 1;
    let column = before[line_start..].chars().count() + 1;
    (saturate(line), saturate(column))
}

fn saturate(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_paths_follow_the_design_format() {
        let root = KeyPath::default();
        assert_eq!(root.key("schema-version").to_string(), "schema-version");
        assert_eq!(
            root.key("rules").key("tool.fmt").key("level").to_string(),
            r#"rules."tool.fmt".level"#
        );
        assert_eq!(
            root.key("architecture")
                .key("boundaries")
                .index(0)
                .key("form")
                .to_string(),
            "architecture.boundaries[0].form"
        );
        assert_eq!(
            root.key("exceptions").index(2).key("reason").to_string(),
            "exceptions[2].reason"
        );
    }

    #[test]
    fn other_keys_are_quoted_with_basic_string_escapes() {
        let root = KeyPath::default();
        assert_eq!(root.key("").to_string(), r#""""#);
        assert_eq!(root.key("a b").to_string(), r#""a b""#);
        assert_eq!(root.key("q\"\\").to_string(), r#""q\"\\""#);
        assert_eq!(root.key("t\tn\n\u{1}").to_string(), r#""t\tn\n\u0001""#);
        assert_eq!(root.key("café").to_string(), r#""café""#);
    }

    #[test]
    fn columns_count_unicode_characters() {
        let source = "a = 1\nné = \"x\"\n";
        assert_eq!(line_column(source, 0), (1, 1));
        let offset = source.rfind('=').expect("second `=`");
        assert_eq!(line_column(source, offset), (2, 4));
    }
}
