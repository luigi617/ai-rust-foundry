//! Comparing the base policy with the current one (DES-0004 section 3.2, "What counts
//! as a weakening").
//!
//! The comparison works on parsed configs, so formatting, key order and the form of a
//! level never matter. Patterns and paths are compared as text.

use std::collections::BTreeSet;

use crate::config::{Boundary, CONFIG_FILE, Config};
use crate::rule::{Finding, Location};

/// The second sentence of every help text.
const APPROVAL: &str = "If this change is intentional, put it in its own pull request for \
                        review by the owners of foundry.toml.";

/// A `(from, deny-entry)` pair of a boundary.
type Pair<'c> = (&'c str, &'c str);

/// Every weakening from `base` to `current`, in the order DES-0004 defines: W5, then
/// W1 by rule ID, then W2 and W3 by pair (W2 first), then W4 by `(rule, path)` (R-026).
pub(super) fn weakenings(base: &Config, current: &Config) -> Vec<Finding> {
    let mut findings = Vec::new();
    findings.extend(schema_version(base, current));
    findings.extend(lowered_levels(base, current));
    findings.extend(boundaries(base.boundaries(), current.boundaries()));
    findings.extend(new_exceptions(base, current));
    findings
}

/// W5: `schema-version` changed, in either direction (R-019).
fn schema_version(base: &Config, current: &Config) -> Option<Finding> {
    let (old, new) = (base.schema_version(), current.schema_version());
    (old != new).then(|| {
        finding(
            format!("schema-version changed from {old} to {new}"),
            &format!("Keep schema-version = {old}."),
            current.schema_version_line(),
        )
    })
}

/// W1: a rule's effective level is lower than at base (R-015). `current.rules()` is in
/// rule-ID order and holds the default level of every rule that is not listed.
fn lowered_levels<'c>(base: &'c Config, current: &'c Config) -> impl Iterator<Item = Finding> + 'c {
    current.rules().iter().filter_map(|now| {
        let old = base.rule(now.id)?.level;
        (now.level < old).then(|| {
            let id = now.id;
            finding(
                format!("rule \"{id}\" lowered from {old} to {}", now.level),
                &format!("Restore \"{id}\" = \"{old}\" and fix the findings of \"{id}\"."),
                now.line,
            )
        })
    })
}

/// W2 and W3: boundary pairs that are gone, and pairs that no longer check
/// dev-dependencies (R-016, R-017).
fn boundaries(base: &[Boundary], current: &[Boundary]) -> Vec<Finding> {
    let current_pairs: BTreeSet<Pair<'_>> = current.iter().flat_map(pairs).collect();
    // `(pair, 0)` is W2 and `(pair, 1)` is W3, so sorting puts W2 first for a pair.
    let mut found: Vec<((Pair<'_>, u8), Finding)> = Vec::new();
    for pair @ (from, entry) in base.iter().flat_map(pairs).collect::<BTreeSet<_>>() {
        if !current_pairs.contains(&pair) {
            let message = format!("boundary \"{from}\" no longer denies \"{entry}\"");
            let help = "Restore the boundary and remove the dependency instead.";
            found.push(((pair, 0), finding(message, help, None)));
            continue;
        }
        let had_dev = base.iter().any(|b| b.include_dev && has_pair(b, pair));
        let with_pair = || current.iter().filter(|b| has_pair(b, pair));
        if had_dev && !with_pair().any(|b| b.include_dev) {
            let message =
                format!("boundary \"{from}\" -> \"{entry}\" no longer checks dev-dependencies");
            let help = "Set include-dev = true again and remove the dev-dependency instead.";
            let line = with_pair().next().and_then(|b| b.line);
            found.push(((pair, 1), finding(message, help, line)));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.into_iter().map(|(_, finding)| finding).collect()
}

/// The `(from, deny-entry)` pairs of one boundary.
fn pairs(boundary: &Boundary) -> impl Iterator<Item = Pair<'_>> {
    let from = boundary.from.as_str();
    boundary
        .deny
        .iter()
        .map(move |entry| (from, entry.as_str()))
}

fn has_pair(boundary: &Boundary, pair: Pair<'_>) -> bool {
    pairs(boundary).any(|p| p == pair)
}

/// W4: exceptions whose `(rule, path)` is not at base (R-018). Each new pair is reported
/// once, with the reason and line of its first entry in file order.
fn new_exceptions(base: &Config, current: &Config) -> Vec<Finding> {
    let old: BTreeSet<(&str, &str)> = base
        .exceptions()
        .iter()
        .map(|e| (e.rule().as_str(), e.path()))
        .collect();
    let mut seen = BTreeSet::new();
    let mut found: Vec<((&str, &str), Finding)> = Vec::new();
    for exception in current.exceptions() {
        let key = (exception.rule().as_str(), exception.path());
        if old.contains(&key) || !seen.insert(key) {
            continue;
        }
        let message = format!(
            "new exception for \"{}\" on \"{}\": {}",
            key.0,
            key.1,
            exception.reason()
        );
        let help = "Remove the exception and fix the code.";
        found.push((key, finding(message, help, exception.line())));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.into_iter().map(|(_, finding)| finding).collect()
}

/// A weakening at `foundry.toml:<line>`, with the approval sentence after `help`.
fn finding(message: String, help: &str, line: Option<u32>) -> Finding {
    Finding {
        message,
        location: Some(Location {
            file: CONFIG_FILE.to_owned(),
            line,
        }),
        help: Some(format!("{help} {APPROVAL}")),
        output: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule::{Level, Rule};
    use crate::test_support::{Fake, fake, passes};

    /// The rule entries every test policy starts with; `[rules]` is open for more.
    const RULES: &str = "schema-version = 1\n[rules]\n\
                         \"integrity.policy-weakening\" = \"allow\"\n";

    fn policy(body: &str) -> Config {
        let source = format!("{RULES}{body}");
        Config::parse(&source).unwrap_or_else(|errors| panic!("invalid policy: {errors:#?}"))
    }

    fn compare(base: &str, current: &str) -> Vec<Finding> {
        weakenings(&policy(base), &policy(current))
    }

    fn messages(findings: &[Finding]) -> Vec<&str> {
        findings.iter().map(|f| f.message.as_str()).collect()
    }

    fn lines(findings: &[Finding]) -> Vec<Option<u32>> {
        findings
            .iter()
            .map(|f| f.location.as_ref().and_then(|l| l.line))
            .collect()
    }

    #[test]
    fn an_unchanged_policy_has_no_weakenings() {
        let body = "\"tool.fmt\" = \"warn\"\n[[architecture.boundaries]]\nfrom = \"a\"\n\
                    deny = [\"b\"]\n";
        assert!(compare(body, body).is_empty());
    }

    // DES-0004 T-019 at library level.
    #[test]
    fn a_lowered_level_names_the_rule_and_its_line() {
        let found = compare(
            "\"tool.clippy\" = \"deny\"\n",
            "\"tool.clippy\" = \"warn\"\n",
        );
        assert_eq!(
            messages(&found),
            ["rule \"tool.clippy\" lowered from deny to warn"]
        );
        assert_eq!(lines(&found), [Some(4)]);
        assert_eq!(
            found[0].help.as_deref(),
            Some(
                "Restore \"tool.clippy\" = \"deny\" and fix the findings of \"tool.clippy\". \
                 If this change is intentional, put it in its own pull request for review by \
                 the owners of foundry.toml."
            )
        );
        let location = found[0].location.as_ref().expect("location");
        assert_eq!(location.file, "foundry.toml");
    }

    // DES-0004 T-020 at library level: the default of every MVP rule is `deny`.
    #[test]
    fn removing_an_entry_at_its_default_is_not_a_weakening() {
        assert!(compare("\"tool.fmt\" = \"deny\"\n", "").is_empty());
        let found = compare("\"tool.fmt\" = \"deny\"\n", "\"tool.fmt\" = \"allow\"\n");
        assert_eq!(
            messages(&found),
            ["rule \"tool.fmt\" lowered from deny to allow"]
        );
    }

    // DES-0004 T-021.
    #[test]
    fn removing_an_entry_with_a_weaker_default_is_reported_without_a_line() {
        static WARNS: Fake = Fake {
            default_level: Level::Warn,
            ..fake("t.warns", passes)
        };
        static REGISTRY: [&dyn Rule; 1] = [&WARNS];
        let parse = |source: &str| {
            Config::parse_with(source, &REGISTRY).unwrap_or_else(|e| panic!("{e:#?}"))
        };
        let base = parse("schema-version = 1\n[rules]\n\"t.warns\" = \"deny\"\n");
        let current = parse("schema-version = 1\n");
        let found = weakenings(&base, &current);
        assert_eq!(
            messages(&found),
            ["rule \"t.warns\" lowered from deny to warn"]
        );
        assert_eq!(lines(&found), [None]);
    }

    // DES-0004 T-028.
    #[test]
    fn a_changed_schema_version_is_reported_first() {
        static REGISTRY: [&dyn Rule; 0] = [];
        let parse = |source: &str| {
            Config::parse_with_versions(source, &REGISTRY, &[1, 2])
                .unwrap_or_else(|e| panic!("{e:#?}"))
        };
        let base = parse("schema-version = 1\n");
        let current = parse("# comment\nschema-version = 2\n");
        let found = weakenings(&base, &current);
        assert_eq!(messages(&found), ["schema-version changed from 1 to 2"]);
        assert_eq!(lines(&found), [Some(2)]);
        assert!(
            found[0]
                .help
                .as_deref()
                .is_some_and(|help| help.starts_with("Keep schema-version = 1. If this"))
        );
        // Either direction.
        assert_eq!(weakenings(&current, &base).len(), 1);
    }

    // DES-0004 T-022, T-023.
    #[test]
    fn removed_pairs_have_no_line() {
        let base = "[[architecture.boundaries]]\nfrom = \"core\"\ndeny = [\"infra\", \"api-*\"]\n";
        let found = compare(base, "");
        assert_eq!(
            messages(&found),
            [
                "boundary \"core\" no longer denies \"api-*\"",
                "boundary \"core\" no longer denies \"infra\"",
            ]
        );
        assert_eq!(lines(&found), [None, None]);

        let current =
            "[[architecture.boundaries]]\nfrom = \"core\"\ndeny = [\"infra\", \"api-v1\"]\n";
        let found = compare(base, current);
        assert_eq!(
            messages(&found),
            ["boundary \"core\" no longer denies \"api-*\""]
        );
    }

    // DES-0004 T-024, T-025.
    #[test]
    fn include_dev_turned_off_points_at_the_boundary() {
        let base =
            "[[architecture.boundaries]]\nfrom = \"a\"\ndeny = [\"b\"]\ninclude-dev = true\n";
        for current in [
            "\n[[architecture.boundaries]]\nfrom = \"a\"\ndeny = [\"b\"]\ninclude-dev = false\n",
            "\n[[architecture.boundaries]]\nfrom = \"a\"\ndeny = [\"b\"]\n",
        ] {
            let found = compare(base, current);
            assert_eq!(
                messages(&found),
                ["boundary \"a\" -> \"b\" no longer checks dev-dependencies"]
            );
            assert_eq!(lines(&found), [Some(5)]);
        }
        let found = compare(base, "");
        assert_eq!(messages(&found), ["boundary \"a\" no longer denies \"b\""]);
    }

    // DES-0004 T-026, T-027, T-031 (b).
    #[test]
    fn new_and_rewritten_exceptions_are_reported() {
        let exception = |path: &str, reason: &str| {
            format!(
                "[[exceptions]]\nrule = \"arch.crate-dependency\"\npath = \"{path}\"\n\
                 reason = \"{reason}\"\n"
            )
        };
        let found = compare("", &exception("crates/**", "Tracked in #1"));
        assert_eq!(
            messages(&found),
            ["new exception for \"arch.crate-dependency\" on \"crates/**\": Tracked in #1"]
        );
        assert_eq!(lines(&found), [Some(4)]);

        let found = compare(
            &exception("crates/legacy/**", "r"),
            &exception("crates/**", "r"),
        );
        assert_eq!(
            messages(&found),
            ["new exception for \"arch.crate-dependency\" on \"crates/**\": r"]
        );
        // Only the reason changed, or the exception was removed.
        assert!(compare(&exception("a/**", "old"), &exception("a/**", "new")).is_empty());
        assert!(compare(&exception("a/**", "r"), "").is_empty());
        // The same pair twice is one new exception.
        let twice = format!("{}{}", exception("a/**", "one"), exception("a/**", "two"));
        assert_eq!(
            messages(&compare("", &twice)),
            ["new exception for \"arch.crate-dependency\" on \"a/**\": one"]
        );
    }

    // DES-0004 T-029.
    #[test]
    fn stricter_changes_are_not_reported() {
        let base = "\"tool.fmt\" = \"warn\"\n[[architecture.boundaries]]\nfrom = \"a\"\n\
                    deny = [\"b\"]\n[[exceptions]]\nrule = \"arch.crate-dependency\"\n\
                    path = \"x/**\"\nreason = \"r\"\n";
        let current = "\"tool.fmt\" = \"deny\"\n[[architecture.boundaries]]\nfrom = \"a\"\n\
                       deny = [\"b\", \"c\"]\ninclude-dev = true\n\
                       [[architecture.boundaries]]\nfrom = \"d\"\ndeny = [\"e\"]\n";
        assert!(compare(base, current).is_empty());
    }

    // DES-0004 T-033 at library level.
    #[test]
    fn weakenings_are_ordered_by_kind_then_key() {
        let base = "\"tool.test\" = \"deny\"\n\"tool.clippy\" = \"deny\"\n\
                    [[architecture.boundaries]]\nfrom = \"z\"\ndeny = [\"b\"]\ninclude-dev = true\n\
                    [[architecture.boundaries]]\nfrom = \"a\"\ndeny = [\"b\"]\n";
        let current = "\"tool.test\" = \"warn\"\n\"tool.clippy\" = \"warn\"\n\
                       [[architecture.boundaries]]\nfrom = \"z\"\ndeny = [\"b\"]\n\
                       [[exceptions]]\nrule = \"arch.crate-dependency\"\npath = \"b/**\"\n\
                       reason = \"r\"\n\
                       [[exceptions]]\nrule = \"arch.crate-dependency\"\npath = \"a/**\"\n\
                       reason = \"r\"\n";
        assert_eq!(
            messages(&compare(base, current)),
            [
                "rule \"tool.clippy\" lowered from deny to warn",
                "rule \"tool.test\" lowered from deny to warn",
                "boundary \"a\" no longer denies \"b\"",
                "boundary \"z\" -> \"b\" no longer checks dev-dependencies",
                "new exception for \"arch.crate-dependency\" on \"a/**\": r",
                "new exception for \"arch.crate-dependency\" on \"b/**\": r",
            ]
        );
    }
}
