//! Library tests for loading and validating `foundry.toml` (DES-0001 section 3.2.2,
//! DES-0002 section 3.2, DES-0004 section 3.2).

use foundry_core::config::{Config, ConfigError, INIT_TEMPLATE};
use foundry_core::{Level, ParamValue, RuleId, registry};

/// A valid start for a file: the schema version and the one rule that needs a parameter.
const HEAD: &str = r#"schema-version = 1

[rules]
"integrity.policy-weakening" = { level = "deny", base = "origin/main" }
"#;

fn config(source: &str) -> Config {
    match Config::parse(source) {
        Ok(config) => config,
        Err(errors) => panic!("expected a valid config, got {errors:#?}"),
    }
}

fn errors(source: &str) -> Vec<ConfigError> {
    match Config::parse(source) {
        Ok(config) => panic!("expected config errors, got {config:#?}"),
        Err(errors) => errors,
    }
}

/// The single error of an invalid config.
fn error(source: &str) -> ConfigError {
    let mut errors = errors(source);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    errors.remove(0)
}

fn keys(source: &str) -> Vec<String> {
    errors(source)
        .into_iter()
        .map(|error| error.key.unwrap_or_default())
        .collect()
}

fn with_head(rest: &str) -> String {
    format!("{HEAD}{rest}")
}

fn level(config: &Config, id: &str) -> Level {
    config
        .rule(registry::find(id).expect("known rule").id())
        .expect("resolved rule")
        .level
}

#[test]
fn valid_config_is_typed() {
    let config = config(&with_head(
        r#""tool.fmt" = "warn"
"tool.test" = { level = "allow" }

[[architecture.boundaries]]
from = "my-domain"
deny = ["my-infra", "my-api-*"]
reason = "Domain logic stays free of I/O."

[[architecture.boundaries]]
from = "my-api-*"
deny = ["my-infra-postgres"]
include-dev = true

[[exceptions]]
rule = "arch.crate-dependency"
path = "crates/legacy/Cargo.toml"
reason = "Tracked in #12"
"#,
    ));
    assert_eq!(level(&config, "tool.fmt"), Level::Warn);
    assert_eq!(level(&config, "tool.test"), Level::Allow);
    let integrity = config
        .rule(RuleId::new("integrity.policy-weakening"))
        .expect("resolved rule");
    assert_eq!(
        integrity.params.get("base"),
        Some(&ParamValue::String("origin/main".to_owned()))
    );

    let boundaries = config.boundaries();
    assert_eq!(boundaries.len(), 2);
    assert_eq!(boundaries[0].from.as_str(), "my-domain");
    let deny: Vec<&str> = boundaries[0].deny.iter().map(|p| p.as_str()).collect();
    assert_eq!(deny, ["my-infra", "my-api-*"]);
    assert!(!boundaries[0].include_dev);
    assert_eq!(
        boundaries[0].reason.as_deref(),
        Some("Domain logic stays free of I/O.")
    );
    assert_eq!(boundaries[0].line, Some(8));
    assert!(boundaries[1].include_dev);
    assert_eq!(boundaries[1].reason, None);
    assert_eq!(boundaries[1].line, Some(13));

    let exceptions = config.exceptions();
    assert_eq!(exceptions.len(), 1);
    assert_eq!(exceptions[0].rule().as_str(), "arch.crate-dependency");
    assert_eq!(exceptions[0].path(), "crates/legacy/Cargo.toml");
    assert_eq!(exceptions[0].reason(), "Tracked in #12");
    assert_eq!(exceptions[0].line(), Some(18));
    assert!(exceptions[0].matches("crates/legacy/Cargo.toml"));
}

#[test]
fn inline_forms_are_accepted() {
    let config = config(&with_head(
        r#"
[architecture]
boundaries = [{ from = "a", deny = ["b"] }]

[[exceptions]]
rule = "arch.crate-dependency"
path = "foundry.toml"
reason = "r"
"#,
    ));
    assert_eq!(config.boundaries().len(), 1);
    assert_eq!(config.exceptions().len(), 1);
}

#[test]
fn rules_are_resolved_in_rule_id_order() {
    let config = config(HEAD);
    let ids: Vec<RuleId> = config.rules().iter().map(|rule| rule.id).collect();
    assert_eq!(ids, registry::ids().collect::<Vec<_>>());
}

// DES-0001 T-009.
#[test]
fn bad_schema_version() {
    let rules = "[rules]\n\"integrity.policy-weakening\" = \"allow\"\n";

    let missing = error(rules);
    assert_eq!(missing.key.as_deref(), Some("schema-version"));
    assert_eq!((missing.line, missing.column), (None, None));

    let string = error(&format!("schema-version = \"1\"\n{rules}"));
    assert_eq!(string.key.as_deref(), Some("schema-version"));
    assert!(string.message.contains("integer"), "{}", string.message);
    assert_eq!((string.line, string.column), (Some(1), Some(18)));

    let two = error(&format!("schema-version = 2\n{rules}"));
    assert_eq!(two.key.as_deref(), Some("schema-version"));
    assert!(two.message.contains('2'), "{}", two.message);
}

// DES-0001 T-010.
#[test]
fn unknown_keys() {
    let top = error(&format!("color = true\n{HEAD}"));
    assert_eq!(top.key.as_deref(), Some("color"));
    assert_eq!(top.file.as_deref(), Some("foundry.toml"));
    assert_eq!((top.line, top.column), (Some(1), Some(1)));

    assert_eq!(
        keys(&with_head(
            r#""tool.fmt" = { level = "deny", color = true }"#
        )),
        [r#"rules."tool.fmt".color"#]
    );
    assert_eq!(
        keys(&with_head(
            "[[architecture.boundaries]]\nfrom = \"a\"\ndeny = [\"b\"]\nform = \"x\"\n"
        )),
        ["architecture.boundaries[0].form"]
    );
    assert_eq!(
        keys(&with_head("[architecture]\nlayers = []\n")),
        ["architecture.layers"]
    );
    assert_eq!(
        keys(&with_head(
            "[[exceptions]]\nrule = \"arch.crate-dependency\"\npath = \"a\"\nreason = \"r\"\nnote = \"n\"\n"
        )),
        ["exceptions[0].note"]
    );
}

// DES-0001 T-011.
#[test]
fn unknown_rule_ids() {
    let known = "known rule IDs: arch.crate-dependency, integrity.policy-weakening, tool.clippy, \
                 tool.fmt, tool.test";

    let in_rules = error(&with_head("\"tool.fmtt\" = \"deny\"\n"));
    assert_eq!(in_rules.key.as_deref(), Some(r#"rules."tool.fmtt""#));
    assert_eq!(in_rules.message, "unknown rule ID `tool.fmtt`");
    assert_eq!(in_rules.help.as_deref(), Some(known));
    assert_eq!((in_rules.line, in_rules.column), (Some(5), Some(1)));

    let in_exception = error(&with_head(
        "[[exceptions]]\nrule = \"arch.nope\"\npath = \"a\"\nreason = \"r\"\n",
    ));
    assert_eq!(in_exception.key.as_deref(), Some("exceptions[0].rule"));
    assert_eq!(in_exception.help.as_deref(), Some(known));
}

// DES-0001 T-011: an unquoted dotted key is a nested table, so the help says to quote it.
#[test]
fn unquoted_dotted_rule_id() {
    let dotted = error(&with_head("tool.fmt = \"deny\"\n"));
    assert_eq!(dotted.key.as_deref(), Some("rules.tool"));
    assert_eq!(dotted.message, "unknown rule ID `tool`");
    let help = dotted.help.unwrap_or_default();
    assert!(
        help.starts_with(
            "write `\"tool.fmt\" = ...` with quotes; an unquoted dotted key creates a nested table"
        ),
        "{help}"
    );
    assert!(help.contains("known rule IDs: "), "{help}");
}

// DES-0001 T-012.
#[test]
fn invalid_level() {
    let error = error(&with_head("\"tool.fmt\" = \"error\"\n"));
    assert_eq!(error.key.as_deref(), Some(r#"rules."tool.fmt""#));
    for level in ["allow", "warn", "deny"] {
        assert!(error.message.contains(level), "{}", error.message);
    }
    assert_eq!((error.line, error.column), (Some(5), Some(14)));

    assert_eq!(
        keys(&with_head("\"tool.fmt\" = { level = \"error\" }\n")),
        [r#"rules."tool.fmt".level"#]
    );
    assert_eq!(
        keys(&with_head("\"tool.fmt\" = { level = 1 }\n")),
        [r#"rules."tool.fmt".level"#]
    );
    assert_eq!(
        keys(&with_head("\"tool.fmt\" = true\n")),
        [r#"rules."tool.fmt""#]
    );
}

// DES-0001 T-013.
#[test]
fn bad_table_form() {
    assert_eq!(
        keys(&with_head("\"tool.fmt\" = { }\n")),
        [r#"rules."tool.fmt".level"#]
    );
    assert_eq!(
        keys(
            "schema-version = 1\n[rules]\n\"integrity.policy-weakening\" = { level = \"deny\", base = 5 }\n"
        ),
        [r#"rules."integrity.policy-weakening".base"#]
    );
    assert_eq!(
        keys(&with_head("[rules.\"tool.fmt\"]\nlvl = \"deny\"\n")),
        [r#"rules."tool.fmt".level"#, r#"rules."tool.fmt".lvl"#]
    );
}

// DES-0001 T-014, DES-0004 T-007, T-008.
#[test]
fn missing_required_parameter() {
    let short = error("schema-version = 1\n[rules]\n\"integrity.policy-weakening\" = \"deny\"\n");
    assert_eq!(
        short.key.as_deref(),
        Some(r#"rules."integrity.policy-weakening".base"#)
    );
    assert_eq!(short.line, Some(3));

    let table = error(
        "schema-version = 1\n[rules]\n\"integrity.policy-weakening\" = { level = \"warn\" }\n",
    );
    assert_eq!(
        table.key.as_deref(),
        Some(r#"rules."integrity.policy-weakening".base"#)
    );

    let unlisted = error("schema-version = 1\n");
    assert_eq!(
        unlisted.key.as_deref(),
        Some(r#"rules."integrity.policy-weakening".base"#)
    );
    assert!(
        unlisted.message.contains("default level"),
        "{}",
        unlisted.message
    );
    let help = unlisted.help.unwrap_or_default();
    assert!(
        help.contains("`base`") && help.contains("\"allow\""),
        "{help}"
    );

    let config =
        config("schema-version = 1\n[rules]\n\"integrity.policy-weakening\" = \"allow\"\n");
    assert_eq!(level(&config, "integrity.policy-weakening"), Level::Allow);
}

// DES-0004 T-009, T-010.
#[test]
fn base_is_checked_only_when_enabled() {
    for base in ["", "--output=/tmp/x"] {
        let source = format!(
            "schema-version = 1\n[rules]\n\"integrity.policy-weakening\" = {{ level = \"deny\", base = {base:?} }}\n"
        );
        let error = error(&source);
        assert_eq!(
            error.key.as_deref(),
            Some(r#"rules."integrity.policy-weakening".base"#),
            "{base:?}"
        );
    }
    config(
        "schema-version = 1\n[rules]\n\"integrity.policy-weakening\" = { level = \"allow\", base = \"\" }\n",
    );
    assert_eq!(
        keys(
            "schema-version = 1\n[rules]\n\"integrity.policy-weakening\" = { level = \"allow\", base = 1 }\n"
        ),
        [r#"rules."integrity.policy-weakening".base"#]
    );
}

// DES-0001 T-015, DES-0002 T-034.
#[test]
fn unlisted_rules_use_their_default_level() {
    let config =
        config("schema-version = 1\n[rules]\n\"integrity.policy-weakening\" = \"allow\"\n");
    for rule in registry::all() {
        if rule.id().as_str() == "integrity.policy-weakening" {
            continue;
        }
        let resolved = config.rule(rule.id()).expect("resolved rule");
        assert_eq!(resolved.level, rule.default_level(), "{}", rule.id());
        assert!(resolved.params.is_empty());
    }
}

// DES-0001 T-016.
#[test]
fn invalid_exceptions() {
    let exception = |fields: &str| with_head(&format!("[[exceptions]]\n{fields}\n"));
    let rule = "rule = \"arch.crate-dependency\"";

    let cases = [
        (
            format!("{rule}\npath = \"crates/**\""),
            "exceptions[0].reason",
            "missing",
        ),
        (
            format!("{rule}\npath = \"crates/**\"\nreason = \"   \""),
            "exceptions[0].reason",
            "whitespace",
        ),
        (
            format!("{rule}\nreason = \"r\""),
            "exceptions[0].path",
            "missing",
        ),
        (
            "path = \"crates/**\"\nreason = \"r\"".to_owned(),
            "exceptions[0].rule",
            "missing",
        ),
        (
            format!("{rule}\npath = \"crates/[x\"\nreason = \"r\""),
            "exceptions[0].path",
            "invalid glob",
        ),
        (
            format!("{rule}\npath = \"/crates/**\"\nreason = \"r\""),
            "exceptions[0].path",
            "`/`",
        ),
        (
            format!("{rule}\npath = \"./crates/**\"\nreason = \"r\""),
            "exceptions[0].path",
            "`./`",
        ),
        (
            format!("{rule}\npath = \"crates/../x\"\nreason = \"r\""),
            "exceptions[0].path",
            "`..`",
        ),
        (
            format!("{rule}\npath = \"\"\nreason = \"r\""),
            "exceptions[0].path",
            "empty",
        ),
        (
            format!("{rule}\npath = 1\nreason = \"r\""),
            "exceptions[0].path",
            "string",
        ),
    ];
    for (fields, key, problem) in cases {
        let error = error(&exception(&fields));
        assert_eq!(error.key.as_deref(), Some(key), "{fields}");
        assert!(
            error.message.contains(problem),
            "{fields}: {}",
            error.message
        );
        assert!(error.line.is_some(), "{fields}");
    }

    assert_eq!(keys(&format!("exceptions = 1\n{HEAD}")), ["exceptions"]);
    assert_eq!(
        keys(&format!("exceptions = [1]\n{HEAD}")),
        ["exceptions[0]"]
    );
}

// DES-0001 T-018.
#[test]
fn every_error_is_reported_in_one_run() {
    let errors = errors(&with_head(
        r#""tool.fmtt" = "deny"
"tool.fmt" = "error"

[[exceptions]]
rule = "arch.crate-dependency"
path = "crates/**"
"#,
    ));
    let keys: Vec<Option<&str>> = errors.iter().map(|error| error.key.as_deref()).collect();
    assert_eq!(
        keys,
        [
            Some(r#"rules."tool.fmtt""#),
            Some(r#"rules."tool.fmt""#),
            Some("exceptions[0].reason"),
        ]
    );
    let lines: Vec<Option<u32>> = errors.iter().map(|error| error.line).collect();
    assert_eq!(lines, [Some(5), Some(6), Some(8)]);
}

#[test]
fn errors_are_ordered_by_position_with_positionless_errors_last() {
    let errors = errors("color = 1\n");
    let keys: Vec<Option<&str>> = errors.iter().map(|error| error.key.as_deref()).collect();
    assert_eq!(
        keys,
        [
            Some("color"),
            Some("schema-version"),
            Some(r#"rules."integrity.policy-weakening".base"#),
        ]
    );
}

#[test]
fn toml_syntax_error_is_reported_on_its_own() {
    let error = error("schema-version = 1\ncolor = \n\"tool.fmtt\" = \"deny\"\n");
    assert_eq!(error.key, None);
    assert_eq!(error.line, Some(2));
    assert!(
        error.message.starts_with("invalid TOML"),
        "{}",
        error.message
    );
}

#[test]
fn wrong_section_types() {
    assert_eq!(keys(&format!("architecture = 1\n{HEAD}")), ["architecture"]);
    assert_eq!(
        keys(&with_head(
            "[architecture]\nboundaries = { from = \"a\" }\n"
        )),
        ["architecture.boundaries"]
    );
    assert_eq!(
        keys("schema-version = 1\nrules = \"deny\"\n"),
        ["rules", r#"rules."integrity.policy-weakening".base"#]
    );
}

// DES-0001 T-034.
#[test]
fn exception_for_a_rule_without_locations() {
    let error = error(&with_head(
        "[[exceptions]]\nrule = \"tool.test\"\npath = \"**\"\nreason = \"r\"\n",
    ));
    assert_eq!(error.key.as_deref(), Some("exceptions[0].rule"));
    assert!(
        error.message.contains("never produces locations")
            && error.message.contains("does not accept exceptions"),
        "{}",
        error.message
    );
}

// DES-0001 T-043, DES-0004 T-011.
#[test]
fn exception_for_a_rule_that_rejects_exceptions() {
    for level in [r#"{ level = "deny", base = "origin/main" }"#, r#""allow""#] {
        let source = format!(
            "schema-version = 1\n[rules]\n\"integrity.policy-weakening\" = {level}\n\
             [[exceptions]]\nrule = \"integrity.policy-weakening\"\npath = \"foundry.toml\"\n\
             reason = \"r\"\n"
        );
        let error = error(&source);
        assert_eq!(error.key.as_deref(), Some("exceptions[0].rule"), "{level}");
        assert!(
            error.message.contains("does not accept exceptions"),
            "{}",
            error.message
        );
    }
}

#[test]
fn exception_for_a_disabled_rule_is_valid() {
    let config = config(&with_head(
        "\"arch.crate-dependency\" = \"allow\"\n[[exceptions]]\nrule = \"arch.crate-dependency\"\n\
         path = \"crates/**\"\nreason = \"r\"\n",
    ));
    assert_eq!(config.exceptions().len(), 1);
}

// DES-0001 T-039.
#[test]
fn exception_glob_semantics() {
    let matches = |glob: &str, file: &str| {
        let config = config(&with_head(&format!(
            "[[exceptions]]\nrule = \"arch.crate-dependency\"\npath = {glob:?}\nreason = \"r\"\n"
        )));
        config.exceptions()[0].matches(file)
    };
    let legacy = "crates/legacy/Cargo.toml";
    assert!(!matches("crates/*", legacy));
    assert!(matches("crates/**/Cargo.toml", legacy));
    assert!(matches("crates/legacy/Cargo.tom?", legacy));
    assert!(matches("crates/**/Cargo.toml", "crates/Cargo.toml"));
    assert!(matches("crates/{legacy,old}/Cargo.toml", legacy));
    assert!(matches("crates/[!x]egacy/Cargo.toml", legacy));
    assert!(!matches("crates/legacy", legacy), "whole path only");
    assert!(matches(r"crates/\*", "crates/*"));
    assert!(!matches(r"crates/\*", "crates/a"));
}

// DES-0002 T-001.
#[test]
fn bad_boundary_from_or_deny() {
    let boundary = |fields: &str| with_head(&format!("[[architecture.boundaries]]\n{fields}\n"));
    let cases = [
        ("deny = [\"my-infra\"]", "architecture.boundaries[0].from"),
        (
            "from = 1\ndeny = [\"my-infra\"]",
            "architecture.boundaries[0].from",
        ),
        ("from = \"a\"", "architecture.boundaries[0].deny"),
        (
            "from = \"a\"\ndeny = \"my-infra\"",
            "architecture.boundaries[0].deny",
        ),
        ("from = \"a\"\ndeny = []", "architecture.boundaries[0].deny"),
        (
            "from = \"a\"\ndeny = [1]",
            "architecture.boundaries[0].deny[0]",
        ),
    ];
    for (fields, key) in cases {
        let error = error(&boundary(fields));
        assert_eq!(error.key.as_deref(), Some(key), "{fields}");
        assert!(error.line.is_some(), "{fields}");
    }
}

// DES-0002 T-002.
#[test]
fn bad_include_dev() {
    assert_eq!(
        keys(&with_head(
            "[[architecture.boundaries]]\nfrom = \"a\"\ndeny = [\"b\"]\ninclude-dev = \"yes\"\n"
        )),
        ["architecture.boundaries[0].include-dev"]
    );
}

// DES-0002 T-003.
#[test]
fn bad_boundary_reason() {
    for reason in ["\"\"", "5"] {
        assert_eq!(
            keys(&with_head(&format!(
                "[[architecture.boundaries]]\nfrom = \"a\"\ndeny = [\"b\"]\nreason = {reason}\n"
            ))),
            ["architecture.boundaries[0].reason"],
            "{reason}"
        );
    }
}

// DES-0002 T-004.
#[test]
fn unknown_boundary_key() {
    let error = error(&with_head(
        "[[architecture.boundaries]]\nfrom = \"a\"\ndeny = [\"b\"]\ninclude_dev = true\n",
    ));
    assert_eq!(
        error.key.as_deref(),
        Some("architecture.boundaries[0].include_dev")
    );
    assert!(error.message.contains("include_dev"), "{}", error.message);
}

// DES-0002 T-005.
#[test]
fn duplicate_boundary_from() {
    let error = error(&with_head(
        "[[architecture.boundaries]]\nfrom = \"my-domain\"\ndeny = [\"a\"]\n\n\
         [[architecture.boundaries]]\nfrom = \"my-domain\"\ndeny = [\"b\"]\n",
    ));
    assert_eq!(
        error.key.as_deref(),
        Some("architecture.boundaries[1].from")
    );
    assert!(
        error.message.contains("#1") && error.message.contains("#2"),
        "{}",
        error.message
    );
}

// DES-0002 T-006.
#[test]
fn invalid_boundary_patterns() {
    let cases = [
        ("\"\"", "[\"b\"]", "architecture.boundaries[0].from"),
        (
            "\"a\"",
            "[\"my-infra?\"]",
            "architecture.boundaries[0].deny[0]",
        ),
        (
            "\"a\"",
            "[\"ok\", \"my infra\"]",
            "architecture.boundaries[0].deny[1]",
        ),
        ("\"a\"", "[\"café\"]", "architecture.boundaries[0].deny[0]"),
    ];
    for (from, deny, key) in cases {
        let source = with_head(&format!(
            "[[architecture.boundaries]]\nfrom = {from}\ndeny = {deny}\n"
        ));
        assert_eq!(keys(&source), [key], "{from} {deny}");
    }
}

#[test]
fn load_reads_the_file_in_the_root() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("foundry.toml"), HEAD).expect("write");
    let config = Config::load(dir.path()).expect("valid config");
    assert_eq!(config.rules().len(), registry::all().len());
}

#[test]
fn load_reports_a_missing_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let errors = Config::load(dir.path()).expect_err("missing file");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].file.as_deref(), Some("foundry.toml"));
    assert_eq!((errors[0].line, errors[0].key.as_deref()), (None, None));
    assert!(
        errors[0].message.contains("not found"),
        "{}",
        errors[0].message
    );
    assert!(
        errors[0]
            .help
            .as_deref()
            .is_some_and(|help| help.contains("cargo foundry init"))
    );
}

#[test]
fn load_reports_invalid_utf8() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("foundry.toml"),
        b"schema-version = 1\n\xff\n",
    )
    .expect("write");
    let errors = Config::load(dir.path()).expect_err("not UTF-8");
    assert_eq!(errors.len(), 1);
    assert!(errors[0].message.contains("UTF-8"), "{}", errors[0].message);
}

// DES-0001 T-005 (R-008, R-009), DES-0004 T-034 (R-027)
#[test]
fn init_template_is_valid_and_lists_every_rule_at_deny() {
    let config = config(INIT_TEMPLATE);
    assert_eq!(config.rules().len(), registry::all().len());
    for rule in config.rules() {
        assert!(rule.line.is_some(), "`{}` is not listed", rule.id);
        assert_eq!(rule.level, Level::Deny, "{}", rule.id);
    }
    let integrity = config
        .rule(RuleId::new("integrity.policy-weakening"))
        .expect("known rule");
    assert_eq!(
        integrity.params.get("base"),
        Some(&ParamValue::String("origin/main".to_owned()))
    );
    assert!(INIT_TEMPLATE.contains(
        "# Set `base` to the branch that changes are merged into.\n\
         \"integrity.policy-weakening\""
    ));
}
