use globset::{GlobBuilder, GlobMatcher};

use crate::rule::RuleId;

/// A validated `[[exceptions]]` entry. Its index is its position in
/// [`Config::exceptions`](super::Config::exceptions).
#[derive(Debug, Clone)]
pub(crate) struct Exception {
    pub(super) rule: RuleId,
    pub(super) path: String,
    pub(super) reason: String,
    pub(super) matcher: GlobMatcher,
    /// The 1-based line where the exception starts, when known (DES-0002 R-007).
    pub(super) line: Option<u32>,
}

impl Exception {
    /// The rule whose problems the exception applies to.
    pub(crate) fn rule(&self) -> RuleId {
        self.rule
    }

    /// The path glob as written in `foundry.toml`.
    pub(crate) fn path(&self) -> &str {
        &self.path
    }

    /// Why the exception exists; never empty or only whitespace.
    pub(crate) fn reason(&self) -> &str {
        &self.reason
    }

    /// The 1-based line where the exception starts in its file, when known.
    pub(crate) fn line(&self) -> Option<u32> {
        self.line
    }

    /// Whether the glob matches a whole root-relative path with `/` separators.
    /// `*` stays in one folder; `**` spans folders.
    pub(crate) fn matches(&self, file: &str) -> bool {
        self.matcher.is_match(file)
    }
}

/// Validates and compiles an exception `path`. Errors when the path is empty, starts
/// with `/` or `./`, contains `..`, or is not a valid glob.
pub(super) fn compile(path: &str) -> Result<GlobMatcher, String> {
    if path.is_empty() {
        return Err("`path` must not be empty".to_owned());
    }
    if path.starts_with('/') {
        return Err(format!(
            "invalid glob {path:?}: it must be relative to the workspace root, not start with `/`"
        ));
    }
    if path.starts_with("./") {
        return Err(format!(
            "invalid glob {path:?}: it must not start with `./`"
        ));
    }
    if path.split('/').any(|segment| segment == "..") {
        return Err(format!(
            "invalid glob {path:?}: it must not contain a `..` segment"
        ));
    }
    GlobBuilder::new(path)
        .literal_separator(true)
        .backslash_escape(true)
        .build()
        .map(|glob| glob.compile_matcher())
        .map_err(|err| format!("invalid glob {path:?}: {}", err.kind()))
}
