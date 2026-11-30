//! `[[exceptions]]` entries and their path globs (DES-0001 section 3.2.2).

use globset::{GlobBuilder, GlobMatcher};

use crate::rule::RuleId;

/// A validated `[[exceptions]]` entry. Its index is its position in
/// [`Config::exceptions`](super::Config::exceptions).
#[derive(Debug, Clone)]
pub struct Exception {
    pub(super) rule: RuleId,
    pub(super) path: String,
    pub(super) reason: String,
    pub(super) line: Option<u32>,
    pub(super) matcher: GlobMatcher,
}

impl Exception {
    /// The rule whose diagnostics the exception applies to.
    pub fn rule(&self) -> RuleId {
        self.rule
    }

    /// The path glob as written in `foundry.toml`.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Why the exception exists; never empty or only whitespace.
    pub fn reason(&self) -> &str {
        &self.reason
    }

    /// The 1-based line where the entry starts, when known.
    pub fn line(&self) -> Option<u32> {
        self.line
    }

    /// Whether the glob matches a whole diagnostic file path, which is relative to the
    /// workspace root and uses `/` as the separator (DES-0001 R-024).
    pub fn matches(&self, file: &str) -> bool {
        self.matcher.is_match(file)
    }
}

/// Validates and compiles an exception `path` with the settings DES-0001 defines.
///
/// # Errors
///
/// Returns a message when the path is empty, starts with `/` or `./`, has a `..`
/// segment, or is rejected by `globset`.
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
