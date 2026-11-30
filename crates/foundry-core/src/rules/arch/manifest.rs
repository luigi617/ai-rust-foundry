//! Finding the line of a dependency declaration in a `Cargo.toml` (DES-0002 R-028).
//!
//! Cargo's data decides what is a violation. The manifest is parsed only to show where
//! the declaration is.

use toml_edit::{Document, Item, TableLike};

use super::metadata::Kind;

/// A parsed `Cargo.toml`, kept for line lookups.
pub(super) struct Manifest {
    document: Document<String>,
}

impl Manifest {
    /// Parses a manifest. Returns `None` when it is not valid TOML.
    pub(super) fn parse(source: String) -> Option<Self> {
        Document::parse(source)
            .ok()
            .map(|document| Self { document })
    }

    /// The 1-based line of the declaration with `key` in the table for `kind` and
    /// `target`: the line of the key, or of the `[dependencies.<key>]` header for the
    /// table form. Target tables are found by comparing their key exactly with
    /// `target`. Returns `None` when the declaration is not found.
    pub(super) fn line_of(&self, kind: Kind, target: Option<&str>, key: &str) -> Option<u32> {
        let root: &dyn TableLike = self.document.as_table();
        let scope = match target {
            None => root,
            Some(target) => root
                .get("target")?
                .as_table_like()?
                .iter()
                .find(|(name, _)| *name == target)?
                .1
                .as_table_like()?,
        };
        let section = section_names(kind)
            .iter()
            .find_map(|name| scope.get(name)?.as_table_like())?;
        let (key, item) = section.get_key_value(key)?;
        let header = match item {
            Item::Table(table) => table.span(),
            _ => None,
        };
        let offset = header.or_else(|| key.span())?.start;
        line_at(self.document.raw(), offset)
    }
}

/// The table names Cargo accepts for a kind, the documented one first.
fn section_names(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Normal => &["dependencies"],
        Kind::Build => &["build-dependencies", "build_dependencies"],
        Kind::Dev => &["dev-dependencies", "dev_dependencies"],
    }
}

/// The 1-based line that holds byte `offset` of `source`.
fn line_at(source: &str, offset: usize) -> Option<u32> {
    let before = source.as_bytes().get(..offset)?;
    let newlines = before.iter().filter(|&&byte| byte == b'\n').count();
    u32::try_from(newlines + 1).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = r#"[package]
name = "my-domain"

[dependencies]
my-infra = { path = "../my-infra" }
infra = { package = "my-infra", path = "../my-infra" }
shared.workspace = true

[dependencies.tabled]
path = "../tabled"

[build-dependencies]
my-infra = { path = "../my-infra" }

[dev_dependencies]
fixtures = "1"

[target.'cfg(unix)'.dependencies]
unixy = "1"

[target.x86_64-pc-windows-msvc.dev-dependencies]
winny = "1"
"#;

    fn line(kind: Kind, target: Option<&str>, key: &str) -> Option<u32> {
        Manifest::parse(MANIFEST.to_owned())
            .expect("valid manifest")
            .line_of(kind, target, key)
    }

    #[test]
    fn finds_keys_in_each_section() {
        assert_eq!(line(Kind::Normal, None, "my-infra"), Some(5));
        assert_eq!(line(Kind::Normal, None, "infra"), Some(6));
        assert_eq!(line(Kind::Normal, None, "shared"), Some(7));
        assert_eq!(line(Kind::Build, None, "my-infra"), Some(13));
        assert_eq!(line(Kind::Dev, None, "fixtures"), Some(16));
    }

    // DES-0002 T-028.
    #[test]
    fn uses_the_header_for_the_table_form_and_matches_targets_exactly() {
        assert_eq!(line(Kind::Normal, None, "tabled"), Some(9));
        assert_eq!(line(Kind::Normal, Some("cfg(unix)"), "unixy"), Some(19));
        assert_eq!(
            line(Kind::Dev, Some("x86_64-pc-windows-msvc"), "winny"),
            Some(22)
        );
        assert_eq!(line(Kind::Normal, Some("cfg( unix )"), "unixy"), None);
    }

    #[test]
    fn missing_declarations_have_no_line() {
        assert_eq!(line(Kind::Dev, None, "my-infra"), None);
        assert_eq!(line(Kind::Normal, None, "unixy"), None);
        assert_eq!(line(Kind::Normal, Some("cfg(windows)"), "unixy"), None);
        assert!(Manifest::parse("x = [".to_owned()).is_none());
    }
}
