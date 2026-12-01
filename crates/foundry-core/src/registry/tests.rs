use super::*;
use crate::rule::{Param, ParamValue};
use crate::test_support::{Fake, fake};

fn ids(registry: &Registry) -> Vec<&'static str> {
    registry.ids().map(RuleId::as_str).collect()
}

// DES-0001 R-025: results are in rule-ID order.
#[test]
fn rules_are_sorted_by_id() {
    let registry = Registry::new(vec![
        Box::new(fake("t.c")),
        Box::new(fake("t.a")),
        Box::new(fake("t.b")),
    ])
    .expect("valid registry");
    assert_eq!(ids(&registry), ["t.a", "t.b", "t.c"]);
    assert_eq!(registry.find("t.b").map(|r| r.id().as_str()), Some("t.b"));
    assert!(registry.find("t.d").is_none());
}

// DES-0001 section 3.2 Rule properties: the design defines no concrete rules.
#[test]
fn builtin_registry_is_empty() {
    assert_eq!(Registry::builtin().ids().len(), 0);
}

// DES-0001 section 3.2 Rule properties: rule IDs and parameter names are valid and unique.
#[test]
fn invalid_registries_are_rejected() {
    let with_params = |names: &[&'static str]| Fake {
        params: names
            .iter()
            .map(|&name| Param {
                name,
                default: ParamValue::Boolean(false),
            })
            .collect(),
        ..fake("t.a")
    };
    let cases: [(Vec<Box<dyn Rule>>, &str); 5] = [
        (vec![Box::new(fake("T.a"))], "rule `T.a`: rule IDs must"),
        (
            vec![Box::new(fake("t.a")), Box::new(fake("t.a"))],
            "rule `t.a`: duplicate rule ID",
        ),
        (
            vec![Box::new(with_params(&["level"]))],
            "rule `t.a`: invalid parameter name \"level\"",
        ),
        (
            vec![Box::new(with_params(&[""]))],
            "rule `t.a`: invalid parameter name \"\"",
        ),
        (
            vec![Box::new(with_params(&["x", "x"]))],
            "rule `t.a`: duplicate parameter `x`",
        ),
    ];
    for (rules, expected) in cases {
        let error = Registry::new(rules).expect_err("invalid registry");
        assert!(error.to_string().starts_with(expected), "{error}");
    }
}

// DES-0001 R-007, R-008: the help for an unknown rule ID lists every known ID.
#[test]
fn known_ids_help_lists_every_id() {
    let registry =
        Registry::new(vec![Box::new(fake("t.b")), Box::new(fake("t.a"))]).expect("valid registry");
    assert_eq!(registry.known_ids_help(), "known rule IDs: t.a, t.b");
    assert_eq!(
        Registry::builtin().known_ids_help(),
        "known rule IDs: (none)"
    );
}
