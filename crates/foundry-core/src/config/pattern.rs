//! Crate name patterns used by `[[architecture.boundaries]]` (DES-0002 section 3.2).

use std::fmt;

/// A validated crate name pattern: a non-empty string of `[A-Za-z0-9_*-]` (DES-0002 R-006).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern(String);

impl Pattern {
    /// Validates a pattern.
    ///
    /// # Errors
    ///
    /// Returns a message when the pattern is empty or has a character outside
    /// `[A-Za-z0-9_*-]`.
    pub fn parse(text: &str) -> Result<Self, String> {
        if text.is_empty() {
            return Err("pattern must not be empty".to_owned());
        }
        if let Some(bad) = text
            .chars()
            .find(|&c| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '*')))
        {
            return Err(format!(
                "pattern {text:?} contains {bad:?}; patterns may only contain A-Z, a-z, 0-9, \
                 `_`, `-` and `*`"
            ));
        }
        Ok(Self(text.to_owned()))
    }

    /// The pattern as written in `foundry.toml`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_names_and_stars() {
        for text in ["my-infra", "my_api_*", "*", "A9"] {
            assert_eq!(Pattern::parse(text).map(|p| p.to_string()), Ok(text.into()));
        }
    }

    // DES-0002 T-006.
    #[test]
    fn rejects_empty_patterns_and_other_characters() {
        for text in ["", "my-infra?", "my infra", "café", "a.b"] {
            assert!(Pattern::parse(text).is_err(), "{text:?}");
        }
    }
}
