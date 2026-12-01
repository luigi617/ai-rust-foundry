use std::fmt;

/// One problem in `foundry.toml`, or the reason no workspace was found
/// (DES-0001 R-009).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    /// The file the error is in, relative to the workspace root: always `foundry.toml`
    /// for errors found while loading the config, and `None` when no workspace was found.
    pub file: Option<String>,
    /// The 1-based line, when the error has a position.
    pub line: Option<u32>,
    /// The 1-based column in Unicode characters, when the error has a position.
    pub column: Option<u32>,
    /// The key path, for example `rules."example.max-size".level`, when the error is
    /// about a key.
    pub key: Option<String>,
    /// What is wrong.
    pub message: String,
    /// How to fix it, where useful.
    pub help: Option<String>,
}

impl ConfigError {
    /// An error about `foundry.toml` as a whole, without a position or key.
    pub(super) fn in_file(message: String) -> Self {
        Self {
            file: Some(super::CONFIG_FILE.to_owned()),
            line: None,
            column: None,
            key: None,
            message,
            help: None,
        }
    }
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
mod tests;
