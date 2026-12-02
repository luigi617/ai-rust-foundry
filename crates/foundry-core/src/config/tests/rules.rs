use std::borrow::Cow;

use super::{Config, error, keys, param, registry, with_head};
use crate::registry::Registry;
use crate::rule::{Level, ParamValue, RuleId};

// DES-0001 R-012: listed rules get their level and parameters; others keep defaults.
#[test]
fn valid_config_is_resolved() {
    let registry = registry();
    let source = with_head(
        r#""example.max-size" = { level = "deny", limit = 80, strict = true }

[[exceptions]]
rule = "example.no-todo"
path = "crates/legacy/**"
reason = "Migration tracked in #12"
"#,
    );
    let config = Config::parse(&source, &registry).expect("valid config");
    let ids: Vec<&str> = config.rules().iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["example.max-size", "example.no-todo"]);
    let max_size = config.rule(RuleId::new("example.max-size")).expect("rule");
    assert_eq!(max_size.level, Level::Deny);
    assert_eq!(
        param(&config, "example.max-size", "limit"),
        Some(ParamValue::Integer(80))
    );
    assert_eq!(
        param(&config, "example.max-size", "name"),
        Some(ParamValue::String(Cow::Borrowed("main")))
    );
    assert_eq!(
        param(&config, "example.max-size", "strict"),
        Some(ParamValue::Boolean(true))
    );
    let exception = &config.exceptions()[0];
    assert_eq!(exception.rule(), RuleId::new("example.no-todo"));
    assert_eq!(exception.path(), "crates/legacy/**");
    assert_eq!(exception.reason(), "Migration tracked in #12");
}

// DES-0001 R-008, R-009: unknown rule IDs in `[rules]` and in exceptions.
#[test]
fn unknown_rule_ids() {
    let known = "known rule IDs: example.max-size, example.no-todo";

    let in_rules = error(&with_head("\"example.no-todoo\" = \"deny\"\n"));
    assert_eq!(in_rules.key.as_deref(), Some(r#"rules."example.no-todoo""#));
    assert_eq!(in_rules.message, "unknown rule ID `example.no-todoo`");
    assert_eq!(in_rules.help.as_deref(), Some(known));
    assert_eq!((in_rules.line, in_rules.column), (Some(4), Some(1)));

    let in_exception = error(&with_head(
        "[[exceptions]]\nrule = \"example.nope\"\npath = \"a\"\nreason = \"r\"\n",
    ));
    assert_eq!(in_exception.key.as_deref(), Some("exceptions[0].rule"));
    assert_eq!(in_exception.help.as_deref(), Some(known));
}

// DES-0001 R-008, R-009: an unquoted dotted key is a nested table, so the help says to
// quote it.
#[test]
fn unquoted_dotted_rule_id() {
    let dotted = error(&with_head("example.no-todo = \"deny\"\n"));
    assert_eq!(dotted.key.as_deref(), Some("rules.example"));
    assert_eq!(dotted.message, "unknown rule ID `example`");
    let help = dotted.help.unwrap_or_default();
    assert!(
        help.starts_with("write `\"example.no-todo\" = ...` with quotes"),
        "{help}"
    );
}

// DES-0001 R-008, R-009: with no rules, any rule ID is unknown and the help says so.
#[test]
fn unknown_rule_with_an_empty_registry() {
    let errors = Config::parse(
        "schema-version = 1\n[rules]\n\"example.no-todo\" = \"deny\"\n",
        &Registry::default(),
    )
    .expect_err("unknown rule");
    assert_eq!(errors[0].help.as_deref(), Some("known rule IDs: (none)"));
}

// DES-0001 R-008, R-009: a level that is not `allow`, `warn` or `deny`.
#[test]
fn invalid_level() {
    let error = error(&with_head("\"example.no-todo\" = \"error\"\n"));
    assert_eq!(error.key.as_deref(), Some(r#"rules."example.no-todo""#));
    for level in ["allow", "warn", "deny"] {
        assert!(error.message.contains(level), "{}", error.message);
    }
    assert_eq!((error.line, error.column), (Some(4), Some(21)));

    for entry in [
        "\"example.no-todo\" = { level = \"error\" }",
        "\"example.no-todo\" = { level = 1 }",
    ] {
        assert_eq!(
            keys(&with_head(entry)),
            [r#"rules."example.no-todo".level"#],
            "{entry}"
        );
    }
    assert_eq!(
        keys(&with_head("\"example.no-todo\" = true\n")),
        [r#"rules."example.no-todo""#]
    );
}

// DES-0001 R-008, R-009: a table entry without `level`, and unknown or mistyped
// parameters, whatever the level.
#[test]
fn bad_table_form_and_parameters() {
    assert_eq!(
        keys(&with_head("\"example.no-todo\" = { }\n")),
        [r#"rules."example.no-todo".level"#]
    );
    assert_eq!(
        keys(&with_head(
            "\"example.max-size\" = { level = \"warn\", limt = 5 }\n"
        )),
        [r#"rules."example.max-size".limt"#]
    );
    let unknown = error(&with_head(
        "\"example.no-todo\" = { level = \"deny\", limit = 5 }\n",
    ));
    assert_eq!(
        unknown.help.as_deref(),
        Some("rule `example.no-todo` has no parameters")
    );
    for (value, expected) in [
        (
            "limit = \"5\"",
            "parameter `limit` must be an integer, found a string",
        ),
        (
            "name = 5",
            "parameter `name` must be a string, found an integer",
        ),
        (
            "strict = 1",
            "parameter `strict` must be a boolean, found an integer",
        ),
        (
            "limit = 5.0",
            "parameter `limit` must be an integer, found a float",
        ),
    ] {
        let source = with_head(&format!(
            "\"example.max-size\" = {{ level = \"allow\", {value} }}\n"
        ));
        let error = error(&source);
        assert_eq!(error.message, expected, "{value}");
        assert!(error.line.is_some() && error.column.is_some(), "{value}");
    }
    assert_eq!(
        keys(&with_head("[rules.\"example.no-todo\"]\nlvl = \"deny\"\n")),
        [
            r#"rules."example.no-todo".level"#,
            r#"rules."example.no-todo".lvl"#
        ]
    );
}
