use std::fmt;

/// The level of a rule. Levels order by strength: `Allow < Warn < Deny`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// The rule is off: it does not run and is listed as disabled.
    Allow,
    /// The rule runs; its problems and errors are shown but never fail the check.
    Warn,
    /// The rule runs; its problems and errors fail the check.
    Deny,
}

impl Level {
    /// Every level, in order of strength.
    pub(crate) const ALL: [Self; 3] = [Self::Allow, Self::Warn, Self::Deny];

    /// The level as written in `foundry.toml`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Warn => "warn",
            Self::Deny => "deny",
        }
    }

    /// The enabled level, or `None` when the rule is off (`allow`).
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

/// The level of a rule that runs. Results use this type, so an `allow` rule cannot
/// have a result.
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
