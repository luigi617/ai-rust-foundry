//! The rule model (DES-0001 section 3.2.3).
//!
//! A rule is a value in the static [registry](crate::registry). It declares its metadata
//! (default level, parameters, whether its findings can have a location, whether it
//! accepts exceptions) and runs against a [`CheckContext`]. A rule can only return
//! findings and notes, or an error: it has no way to report "passed" directly.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::{Path, PathBuf};

use crate::config::{Boundary, Config};

/// The stable ID of a rule, for example `tool.fmt`.
///
/// Rule IDs are never renamed (DES-0001 section 3.4). They order and compare as strings,
/// which gives the rule-ID order used for running and reporting rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuleId(&'static str);

impl RuleId {
    /// Creates a rule ID from its text.
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    /// The ID as text.
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for RuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// The level a rule is configured at. Levels order by strength: `Allow < Warn < Deny`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// The rule is disabled and does not run.
    Allow,
    /// The rule runs; its failures and errors are reported but do not fail the check.
    Warn,
    /// The rule runs; its failures and errors fail the check.
    Deny,
}

impl Level {
    /// The level as written in `foundry.toml`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Warn => "warn",
            Self::Deny => "deny",
        }
    }

    /// The enabled level, or `None` when the rule is disabled (`allow`).
    pub const fn enabled(self) -> Option<EnabledLevel> {
        match self {
            Self::Allow => None,
            Self::Warn => Some(EnabledLevel::Warn),
            Self::Deny => Some(EnabledLevel::Deny),
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The level of a rule that runs. Results use this type, so a disabled rule cannot
/// produce a result. Ordered by strength: `Warn < Deny`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EnabledLevel {
    /// See [`Level::Warn`].
    Warn,
    /// See [`Level::Deny`].
    Deny,
}

impl EnabledLevel {
    /// The level as written in `foundry.toml`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Warn => "warn",
            Self::Deny => "deny",
        }
    }
}

impl From<EnabledLevel> for Level {
    fn from(level: EnabledLevel) -> Self {
        match level {
            EnabledLevel::Warn => Self::Warn,
            EnabledLevel::Deny => Self::Deny,
        }
    }
}

impl fmt::Display for EnabledLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The TOML type of a rule parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamType {
    /// A TOML string.
    String,
}

impl ParamType {
    /// The type's name, as shown in docs and config errors.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::String => "string",
        }
    }
}

/// The value of a rule parameter. Config validation only builds values of the
/// parameter's declared [`ParamType`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParamValue {
    /// A [`ParamType::String`] value.
    String(String),
}

impl ParamValue {
    /// The value as text, if it is a string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(text) => Some(text),
        }
    }
}

/// A parameter that a rule accepts in the table form of its `[rules]` entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParamSpec {
    /// The key in the rule's table, for example `base`.
    pub name: &'static str,
    /// The type the value must have.
    pub ty: ParamType,
    /// Whether the parameter must be present when the rule's level is not `allow`.
    pub required: bool,
    /// What the parameter means, as printed by `explain`.
    pub description: &'static str,
}

/// A titled block of rule documentation, for rule-specific topics such as the
/// configuration keys of `arch.crate-dependency`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocSection {
    /// The heading, without a trailing colon.
    pub title: &'static str,
    /// The text, wrapped to fit the terminal. Lines are separated by `\n`.
    pub body: &'static str,
}

/// The documentation of a rule, printed by `cargo foundry explain` (DES-0001 R-012).
///
/// The default level, parameters and exception support come from the [`Rule`] itself,
/// so they cannot disagree with the rule's behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleDoc {
    /// One line: what the rule requires.
    pub summary: &'static str,
    /// What the rule checks and why it matters.
    pub purpose: &'static str,
    /// Rule-specific topics, printed in order after the metadata.
    pub sections: &'static [DocSection],
    /// How to fix a violation.
    pub fix: &'static str,
    /// What the rule does not check and known ways around it (charter principle 11).
    pub limits: &'static str,
    /// An example `foundry.toml` excerpt.
    pub example: &'static str,
}

/// Where a finding is, relative to the workspace root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    /// The file, relative to the workspace root, with `/` as the separator.
    pub file: String,
    /// The 1-based line, when known.
    pub line: Option<u32>,
}

/// One problem a rule found. The engine adds the rule ID and level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// What is wrong.
    pub message: String,
    /// Where it is, when the problem has a place in a file.
    pub location: Option<Location>,
    /// How to fix it.
    pub help: Option<String>,
    /// Text from an external tool, as prepared by the rule.
    pub output: Option<String>,
}

/// What a rule that completed returns.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuleOutcome {
    /// The problems found, in the order the rule's design defines.
    pub findings: Vec<Finding>,
    /// Information only; notes never change the status.
    pub notes: Vec<String>,
    /// A level for this run's result. The engine uses it only when it is stronger than
    /// the resolved level, so a rule can raise its level but never lower it.
    pub level_override: Option<EnabledLevel>,
}

/// Why a rule could not complete. The engine reports it as status `error`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleError {
    /// What went wrong; never empty.
    pub reason: String,
    /// How to fix it, for example an install command.
    pub help: Option<String>,
}

/// What a rule runs against.
#[derive(Debug, Clone)]
pub struct CheckContext {
    root: PathBuf,
    cargo: OsString,
    manifest_path: Option<PathBuf>,
    boundaries: Vec<Boundary>,
    policy: Option<Config>,
    progress: Option<fn(&str)>,
}

impl CheckContext {
    /// Creates a context for the workspace at `root`, running Cargo commands with the
    /// program `cargo` (DES-0001 section 3.2.1, "Which `cargo`").
    pub fn new(root: impl Into<PathBuf>, cargo: impl Into<OsString>) -> Self {
        Self {
            root: root.into(),
            cargo: cargo.into(),
            manifest_path: None,
            boundaries: Vec::new(),
            policy: None,
            progress: None,
        }
    }

    /// Sets the `--manifest-path` the user gave. Cargo commands that select the
    /// workspace pass it on. A relative path is resolved against the directory Cargo
    /// commands run in, which is [`root`](Self::root), so callers should make it
    /// absolute.
    #[must_use]
    pub fn with_manifest_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.manifest_path = Some(path.into());
        self
    }

    /// Sets the validated `[[architecture.boundaries]]`, in file order, that
    /// `arch.crate-dependency` checks. Without this call there are none.
    #[must_use]
    pub fn with_boundaries(mut self, boundaries: Vec<Boundary>) -> Self {
        self.boundaries = boundaries;
        self
    }

    /// Sets the policy loaded for this run: the `foundry.toml` on disk, which
    /// `integrity.policy-weakening` compares with its base version (DES-0004 R-006).
    #[must_use]
    pub fn with_policy(mut self, policy: Config) -> Self {
        self.policy = Some(policy);
        self
    }

    /// Sets where progress lines go, for example to stderr in human format (DES-0003
    /// R-028). Without this call, progress lines are dropped.
    #[must_use]
    pub fn with_progress(mut self, progress: fn(&str)) -> Self {
        self.progress = Some(progress);
        self
    }

    /// The workspace root: the directory that holds the root `Cargo.toml` and
    /// `foundry.toml`.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The program to run for every Cargo command.
    pub fn cargo(&self) -> &OsStr {
        &self.cargo
    }

    /// The `--manifest-path` the user gave, if any.
    pub fn manifest_path(&self) -> Option<&Path> {
        self.manifest_path.as_deref()
    }

    /// The architecture boundaries, in file order.
    pub fn boundaries(&self) -> &[Boundary] {
        &self.boundaries
    }

    /// The policy loaded for this run, if any.
    pub fn policy(&self) -> Option<&Config> {
        self.policy.as_ref()
    }

    /// Reports one line of progress, such as the command a rule is about to run.
    pub fn progress(&self, line: &str) {
        if let Some(progress) = self.progress {
            progress(line);
        }
    }
}

/// A check that Foundry runs (DES-0001 section 3.2.3).
///
/// Rules live in a static registry, so they must be `Sync`.
pub trait Rule: Sync {
    /// The rule's stable ID.
    fn id(&self) -> RuleId;
    /// The level used when `[rules]` does not list the rule.
    fn default_level(&self) -> Level;
    /// The parameters the rule accepts in the table form of its `[rules]` entry.
    fn params(&self) -> &'static [ParamSpec];
    /// Whether the rule's findings can have a location.
    fn has_locations(&self) -> bool;
    /// Whether `[[exceptions]]` may name this rule.
    fn accepts_exceptions(&self) -> bool;
    /// A notice shown with the disabled rules when the rule is at level `allow`.
    fn disabled_notice(&self) -> Option<&'static str>;
    /// The text printed by `cargo foundry explain`.
    fn doc(&self) -> &'static RuleDoc;
    /// Checks the value of one of the rule's parameters, which already has the declared
    /// type. Config validation calls it only when the rule's level is not `allow`. The
    /// default accepts every value.
    ///
    /// # Errors
    ///
    /// Returns a message saying why the value is invalid. It is reported as a config
    /// error on the parameter.
    fn check_param(&self, _name: &str, _value: &ParamValue) -> Result<(), String> {
        Ok(())
    }
    /// Runs the rule.
    ///
    /// # Errors
    ///
    /// Returns a [`RuleError`] when the rule cannot complete, for example because a
    /// tool it needs cannot be started.
    fn run(&self, ctx: &CheckContext) -> Result<RuleOutcome, RuleError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_order_by_strength() {
        assert!(Level::Allow < Level::Warn && Level::Warn < Level::Deny);
        assert!(EnabledLevel::Warn < EnabledLevel::Deny);
    }

    #[test]
    fn only_allow_is_disabled() {
        assert_eq!(Level::Allow.enabled(), None);
        assert_eq!(Level::Warn.enabled(), Some(EnabledLevel::Warn));
        assert_eq!(Level::Deny.enabled(), Some(EnabledLevel::Deny));
        assert_eq!(Level::from(EnabledLevel::Deny), Level::Deny);
    }

    #[test]
    fn levels_display_as_config_text() {
        assert_eq!(Level::Allow.to_string(), "allow");
        assert_eq!(EnabledLevel::Warn.to_string(), "warn");
        assert_eq!(RuleId::new("tool.fmt").to_string(), "tool.fmt");
    }
}
