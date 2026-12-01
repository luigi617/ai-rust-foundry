use std::collections::BTreeSet;

use crate::config::{CONFIG_FILE, Config, ConfigError};
use crate::rule::RuleId;

/// `foundry.toml` at the merge base, as read from git (DES-0002 R-002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BaseFile {
    /// The base has no `foundry.toml`, so it counts as the default config.
    Missing,
    /// The base has a `foundry.toml` that cannot be read, for the given reason.
    Unreadable(String),
    /// The bytes of `foundry.toml` at the base.
    Contents(Vec<u8>),
}

/// The kind of a weaker change (DES-0002 section 3.2, "What counts as weaker").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChangeKind {
    /// A rule's level is lower than at the base.
    LevelLowered,
    /// An exception whose `(rule, path)` pair is not at the base.
    ExceptionAdded,
    /// A parameter value differs from the base.
    ParameterChanged,
}

impl ChangeKind {
    /// The kind as written in JSON output.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LevelLowered => "level-lowered",
            Self::ExceptionAdded => "exception-added",
            Self::ParameterChanged => "parameter-changed",
        }
    }
}

/// One change that makes `foundry.toml` weaker than at the base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// What changed.
    pub kind: ChangeKind,
    /// The rule the change is about.
    pub rule: RuleId,
    /// The change in words, for example "`example.no-todo` lowered from deny to warn".
    pub message: String,
    /// The 1-based line in `foundry.toml`. Always known for a file that was read.
    pub line: Option<u32>,
    /// Whether `line` is in the base file, for an entry the current file removed
    /// (DES-0002 R-007).
    pub base: bool,
}

impl Change {
    /// The file the line is in: always `foundry.toml`.
    pub fn file(&self) -> &'static str {
        CONFIG_FILE
    }
}

/// The overall result of a policy diff (DES-0002 section 3.2, "Result and exit code").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiffStatus {
    /// Nothing is weaker.
    Passed,
    /// At least one change is weaker.
    Weaker,
    /// The comparison did not run.
    Error,
}

impl DiffStatus {
    /// The status as written in reports.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Weaker => "weaker",
            Self::Error => "error",
        }
    }
}

/// The result of comparing `foundry.toml` with its version at the base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyDiff {
    changes: Vec<Change>,
    notes: Vec<String>,
    errors: Vec<ConfigError>,
}

impl PolicyDiff {
    /// Compares a valid current config with the base file. The base is read with the
    /// rules of the current config.
    pub fn compare(current: &Config<'_>, base: &BaseFile) -> Self {
        let (base, notes) = base_config(base, current);
        Self {
            changes: changes(current, &base),
            notes,
            errors: Vec::new(),
        }
    }

    /// A comparison that did not run, because of `errors` (DES-0002 R-009).
    pub fn error(errors: Vec<ConfigError>) -> Self {
        Self {
            changes: Vec::new(),
            notes: Vec::new(),
            errors,
        }
    }

    /// `error` when the comparison did not run, `weaker` when something is weaker,
    /// otherwise `passed`.
    pub fn status(&self) -> DiffStatus {
        if !self.errors.is_empty() {
            DiffStatus::Error
        } else if !self.changes.is_empty() {
            DiffStatus::Weaker
        } else {
            DiffStatus::Passed
        }
    }

    /// The weaker changes, sorted by line, then message; base lines last
    /// (DES-0002 R-007).
    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    /// Notes about the base file (DES-0002 R-010). They never change the status.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// Why the comparison did not run.
    pub fn errors(&self) -> &[ConfigError] {
        &self.errors
    }
}

const DEFAULT_USED: &str = "the default config is used as the base";

/// The base config and its notes. A missing file is the default config (DES-0002
/// R-002). A file that cannot be read is the default config, and entries that name an
/// unknown rule are skipped, each with a note (DES-0002 R-010). Unknown parameters of
/// known rules are skipped the same way, so one parameter removed in an upgrade does
/// not drop every other base entry.
fn base_config<'r>(base: &BaseFile, current: &Config<'r>) -> (Config<'r>, Vec<String>) {
    let registry = current.registry();
    let default = || Config::default_for(registry);
    let source = match base {
        BaseFile::Missing => return (default(), Vec::new()),
        BaseFile::Unreadable(reason) => {
            let note =
                format!("cannot read the base `{CONFIG_FILE}` ({reason}), so {DEFAULT_USED}");
            return (default(), vec![note]);
        }
        BaseFile::Contents(bytes) => match std::str::from_utf8(bytes) {
            Ok(source) => source,
            Err(_) => {
                let note =
                    format!("the base `{CONFIG_FILE}` is not valid UTF-8, so {DEFAULT_USED}");
                return (default(), vec![note]);
            }
        },
    };
    match Config::parse_known_rules(source, registry) {
        Ok((config, skipped)) => {
            let notes = skipped
                .iter()
                .map(|error| {
                    format!(
                        "the base `{CONFIG_FILE}` names {}{}; that entry is skipped",
                        error.message,
                        on_line(error.line)
                    )
                })
                .collect();
            (config, notes)
        }
        // Unknown rules and parameters are not among `errors`, so the note cites a real
        // reason.
        Err(errors) => {
            let first = errors.first();
            let message = first
                .and_then(|error| error.message.lines().next())
                .unwrap_or_default();
            let note = format!(
                "the base `{CONFIG_FILE}` is not valid for this version of Foundry{} \
                 ({message}), so {DEFAULT_USED}",
                on_line(first.and_then(|error| error.line))
            );
            (default(), vec![note])
        }
    }
}

fn on_line(line: Option<u32>) -> String {
    line.map(|line| format!(" on line {line}"))
        .unwrap_or_default()
}

/// Every change that makes `current` weaker than `base`, sorted by line, then message,
/// with base lines last (DES-0002 R-003 to R-007). Both configs have the same rules.
fn changes(current: &Config<'_>, base: &Config<'_>) -> Vec<Change> {
    let mut changes = Vec::new();
    for rule in current.rules() {
        let Some(old) = base.rules().iter().find(|old| old.id == rule.id) else {
            continue;
        };
        // DES-0002 R-003: a lower level, with default levels for unlisted rules.
        // A raised level is not reported (R-006).
        if rule.level < old.level {
            let message = format!("`{}` lowered from {} to {}", rule.id, old.level, rule.level);
            let line = |config: &Config<'_>| config.lines().levels.get(&rule.id).copied();
            changes.push(change(
                ChangeKind::LevelLowered,
                rule.id,
                message,
                line(current),
                line(base),
            ));
        }
        // DES-0002 R-005: every parameter value that differs, in either direction.
        // Both sides hold every parameter, with defaults for unlisted ones.
        for (name, value) in rule.params.iter() {
            let Some(old_value) = old.params.get(name) else {
                continue;
            };
            if value != old_value {
                let message = format!(
                    "`{}` parameter `{name}` changed from {old_value} to {value}",
                    rule.id
                );
                let line =
                    |config: &Config<'_>| config.lines().params.get(&(rule.id, name)).copied();
                changes.push(change(
                    ChangeKind::ParameterChanged,
                    rule.id,
                    message,
                    line(current),
                    line(base),
                ));
            }
        }
    }

    // DES-0002 R-004: an exception whose `(rule, path)` pair is not at the base. The
    // reason is not compared (R-006).
    let base_pairs: BTreeSet<(RuleId, &str)> = base
        .exceptions()
        .iter()
        .map(|exception| (exception.rule(), exception.path()))
        .collect();
    for exception in current.exceptions() {
        if !base_pairs.contains(&(exception.rule(), exception.path())) {
            changes.push(Change {
                kind: ChangeKind::ExceptionAdded,
                rule: exception.rule(),
                message: format!(
                    "new exception for `{}` on `{}`: {:?}",
                    exception.rule(),
                    escape_controls(exception.path()),
                    exception.reason()
                ),
                line: exception.line(),
                base: false,
            });
        }
    }

    changes.sort_by(|a, b| {
        let key = |c: &Change| (c.base, c.line.is_none(), c.line);
        key(a).cmp(&key(b)).then_with(|| a.message.cmp(&b.message))
    });
    changes
}

/// `text` with control characters escaped, so that a path cannot move the cursor or
/// break a line of the report. Other characters are kept as written.
fn escape_controls(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() {
                c.escape_default().to_string()
            } else {
                c.to_string()
            }
        })
        .collect()
}

/// A change at its line in the current file, or at its base line when the current file
/// does not list the entry (DES-0002 R-007).
fn change(
    kind: ChangeKind,
    rule: RuleId,
    message: String,
    current: Option<u32>,
    base: Option<u32>,
) -> Change {
    let (line, base) = match (current, base) {
        (Some(line), _) => (Some(line), false),
        (None, Some(line)) => (Some(line), true),
        (None, None) => (None, false),
    };
    Change {
        kind,
        rule,
        message,
        line,
        base,
    }
}

#[cfg(test)]
mod tests;
