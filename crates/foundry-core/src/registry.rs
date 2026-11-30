//! The static registry of the rules Foundry knows (DES-0001 section 3.2.3).

use crate::rule::{Rule, RuleId};
use crate::rules::{arch, integrity, tool};

/// Every known rule, in ascending rule-ID order.
static RULES: [&dyn Rule; 5] = [
    &arch::CrateDependency,
    &integrity::PolicyWeakening,
    &tool::CLIPPY,
    &tool::FMT,
    &tool::TEST,
];

/// Every known rule, in ascending rule-ID order: the order in which rules run and are
/// reported.
pub fn all() -> &'static [&'static dyn Rule] {
    &RULES
}

/// The rule with the given ID, if Foundry knows it.
pub fn find(id: &str) -> Option<&'static dyn Rule> {
    RULES.iter().copied().find(|rule| rule.id().as_str() == id)
}

/// The IDs of every known rule, in ascending order.
pub fn ids() -> impl Iterator<Item = RuleId> {
    RULES.iter().map(|rule| rule.id())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::rule::{CheckContext, Level, ParamType};

    #[test]
    fn rules_are_sorted_by_unique_id() {
        let ids: Vec<RuleId> = ids().collect();
        assert!(ids.windows(2).all(|pair| pair[0] < pair[1]), "{ids:?}");
    }

    #[test]
    fn registry_holds_the_mvp_rules() {
        let ids: Vec<&str> = ids().map(RuleId::as_str).collect();
        assert_eq!(
            ids,
            [
                "arch.crate-dependency",
                "integrity.policy-weakening",
                "tool.clippy",
                "tool.fmt",
                "tool.test",
            ]
        );
    }

    #[test]
    fn find_returns_the_rule_with_that_id() {
        for rule in all() {
            let found = find(rule.id().as_str()).map(|r| r.id());
            assert_eq!(found, Some(rule.id()));
        }
        assert!(find("tool.fmtt").is_none());
    }

    // DES-0002 R-036, DES-0003 3.1, DES-0004 3.1: every MVP rule defaults to `deny`.
    #[test]
    fn every_mvp_rule_defaults_to_deny() {
        for rule in all() {
            assert_eq!(rule.default_level(), Level::Deny, "{}", rule.id());
        }
    }

    // DES-0001 3.2.2, DES-0003 R-026, DES-0004 R-009.
    #[test]
    fn exception_support_matches_the_designs() {
        let support = |id: &str| {
            let rule = find(id).expect("known rule");
            (rule.has_locations(), rule.accepts_exceptions())
        };
        assert_eq!(support("arch.crate-dependency"), (true, true));
        assert_eq!(support("integrity.policy-weakening"), (true, false));
        for id in ["tool.clippy", "tool.fmt", "tool.test"] {
            assert_eq!(support(id), (false, false), "{id}");
        }
    }

    // DES-0003 3.2.1, DES-0004 3.1: only `integrity.policy-weakening` has a parameter.
    #[test]
    fn parameters_match_the_designs() {
        for rule in all() {
            let params = rule.params();
            if rule.id().as_str() == "integrity.policy-weakening" {
                assert_eq!(params.len(), 1);
                assert_eq!(params[0].name, "base");
                assert_eq!(params[0].ty, ParamType::String);
                assert!(params[0].required);
            } else {
                assert!(params.is_empty(), "{}", rule.id());
            }
        }
    }

    // DES-0004 R-029: the only disabled notice in the MVP.
    #[test]
    fn only_policy_weakening_has_a_disabled_notice() {
        for rule in all() {
            let expected = (rule.id().as_str() == "integrity.policy-weakening").then_some(
                "integrity.policy-weakening is disabled: policy changes are not checked",
            );
            assert_eq!(rule.disabled_notice(), expected, "{}", rule.id());
        }
    }

    #[test]
    fn unbuilt_rules_are_errors() {
        let config = Config::parse(
            "schema-version = 1\n[rules]\n\"integrity.policy-weakening\" = \"allow\"\n",
        )
        .expect("valid config");
        for rule in all() {
            if rule.id().as_str() == "arch.crate-dependency" {
                continue;
            }
            let err = rule
                .run(&CheckContext::new(".", "cargo"), &config)
                .expect_err("rules are stubs");
            assert!(!err.reason.is_empty());
        }
    }
}
