use std::fmt;

/// A rule's stable ID: `group.name`, lowercase. IDs never change and sort as strings,
/// which gives the run and report order.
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

    /// Whether the ID has the form `group.name`, where both parts are non-empty, start
    /// with a lowercase ASCII letter and contain only `a-z`, `0-9` and `-`.
    pub(crate) fn is_valid(self) -> bool {
        let part = |text: &str| {
            text.starts_with(|c: char| c.is_ascii_lowercase())
                && text
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        };
        self.0
            .split_once('.')
            .is_some_and(|(group, name)| part(group) && part(name))
    }
}

impl fmt::Display for RuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
