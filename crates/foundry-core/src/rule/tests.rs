use std::borrow::Cow;

use super::*;

// DES-0001 R-012, R-013: levels, and `allow` turns a rule off.
#[test]
fn levels_order_by_strength_and_only_allow_is_off() {
    assert!(Level::Allow < Level::Warn && Level::Warn < Level::Deny);
    assert_eq!(Level::Allow.enabled(), None);
    assert_eq!(Level::Warn.enabled(), Some(EnabledLevel::Warn));
    assert_eq!(Level::Deny.enabled(), Some(EnabledLevel::Deny));
    assert_eq!(Level::from(EnabledLevel::Deny), Level::Deny);
    assert_eq!(EnabledLevel::Warn.to_string(), "warn");
}

// DES-0001 section 3.2 Rule properties: the rule ID format.
#[test]
fn rule_ids_are_lowercase_group_dot_name() {
    for id in ["example.no-todo", "a.b", "tool2.x-1"] {
        assert!(RuleId::new(id).is_valid(), "{id}");
    }
    for id in [
        "",
        "example",
        "Example.x",
        "a.b.c",
        ".x",
        "a.",
        "a.-x",
        "a_b.c",
    ] {
        assert!(!RuleId::new(id).is_valid(), "{id}");
    }
}

// DES-0001 R-006: a parameter's type is the type of its default.
#[test]
fn parameter_type_comes_from_the_default() {
    let param = Param {
        name: "limit",
        default: ParamValue::Integer(500),
    };
    assert_eq!(param.ty(), ParamType::Integer);
    assert_eq!(param.default.to_string(), "500");
    assert_eq!(
        ParamValue::String(Cow::Borrowed("a\"b")).to_string(),
        r#""a\"b""#
    );
    assert_eq!(ParamValue::Boolean(true).as_bool(), Some(true));
    assert_eq!(ParamValue::Boolean(true).as_str(), None);
}
