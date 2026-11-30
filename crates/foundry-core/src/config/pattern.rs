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

    /// Whether the pattern covers the whole of `name` (DES-0002 R-007 to R-010).
    ///
    /// `*` matches zero or more characters. Every other character matches itself,
    /// ignoring ASCII case, except that `-` and `_` match each other. Characters that are
    /// not ASCII can only be matched by `*`.
    pub fn matches(&self, name: &str) -> bool {
        let pattern = self.0.as_bytes();
        let name = name.as_bytes();
        // Greedy matching that backtracks only to the most recent `*`: with a single
        // wildcard kind, this finds a match whenever one exists.
        let (mut p, mut n) = (0, 0);
        let mut last_star: Option<(usize, usize)> = None;
        while n < name.len() {
            match pattern.get(p) {
                Some(b'*') => {
                    last_star = Some((p, n));
                    p += 1;
                }
                Some(&c) if fold(c) == fold(name[n]) => {
                    p += 1;
                    n += 1;
                }
                _ => match last_star {
                    Some((star, matched)) => {
                        p = star + 1;
                        n = matched + 1;
                        last_star = Some((star, n));
                    }
                    None => return false,
                },
            }
        }
        pattern[p..].iter().all(|&c| c == b'*')
    }
}

/// A byte with ASCII case and the `-`/`_` difference removed.
fn fold(byte: u8) -> u8 {
    if byte == b'_' {
        b'-'
    } else {
        byte.to_ascii_lowercase()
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

    fn matches(pattern: &str, name: &str) -> bool {
        Pattern::parse(pattern)
            .expect("valid pattern")
            .matches(name)
    }

    // DES-0002 T-007: R-007, R-008.
    #[test]
    fn stars_match_any_run_and_the_whole_name_must_match() {
        assert!(matches("my-api-*", "my-api-http"));
        assert!(!matches("my-api-*", "my-api"));
        assert!(!matches("my-api-*", "other-my-api-x"));
        assert!(matches("my-infra*", "my-infra"));
        assert!(matches("*", ""));
        assert!(matches("*", "anything"));
        assert!(matches("a*b*c", "aXbYbZc"));
        assert!(!matches("a*b*c", "aXbYbZ"));
        assert!(matches("*-x", "a-b-x"));
        assert!(!matches("my-infra", "my-infra2"));
        assert!(!matches("my-infra", "my-infr"));
    }

    // DES-0002 T-008: R-009, R-010.
    #[test]
    fn case_and_dash_underscore_are_ignored() {
        assert!(matches("my-infra", "my_infra"));
        assert!(matches("My-Infra", "my-infra"));
        assert!(matches("my_api_*", "My-Api-Grpc"));
        assert!(!matches("my-infra", "myinfra"));
    }

    #[test]
    fn non_ascii_characters_only_match_stars() {
        assert!(matches("caf*", "café"));
        assert!(!matches("cafe", "café"));
        assert!(matches("*", "日本"));
    }

    // DES-0002 T-006.
    #[test]
    fn rejects_empty_patterns_and_other_characters() {
        for text in ["", "my-infra?", "my infra", "café", "a.b"] {
            assert!(Pattern::parse(text).is_err(), "{text:?}");
        }
    }
}
