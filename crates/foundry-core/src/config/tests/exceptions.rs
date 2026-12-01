use super::{Config, error, keys, registry, with_head};

// DES-0001 R-008, R-009: exceptions with a missing field, blank reason, bad path or
// wrong type, and `[[exceptions]]` or `[rules]` of the wrong type.
#[test]
fn invalid_exceptions() {
    let exception = |fields: &str| with_head(&format!("[[exceptions]]\n{fields}\n"));
    let rule = "rule = \"example.no-todo\"";
    let cases = [
        (format!("{rule}\npath = \"crates/**\""), "reason", "missing"),
        (
            format!("{rule}\npath = \"crates/**\"\nreason = \"   \""),
            "reason",
            "blank",
        ),
        (format!("{rule}\nreason = \"r\""), "path", "missing"),
        (
            "path = \"crates/**\"\nreason = \"r\"".to_owned(),
            "rule",
            "missing",
        ),
        (
            format!("{rule}\npath = \"crates/[x\"\nreason = \"r\""),
            "path",
            "invalid glob",
        ),
        (
            format!("{rule}\npath = \"/crates/**\"\nreason = \"r\""),
            "path",
            "`/`",
        ),
        (
            format!("{rule}\npath = \"./crates/**\"\nreason = \"r\""),
            "path",
            "`./`",
        ),
        (
            format!("{rule}\npath = \"crates/../x\"\nreason = \"r\""),
            "path",
            "`..`",
        ),
        (
            format!("{rule}\npath = \"\"\nreason = \"r\""),
            "path",
            "empty",
        ),
        (
            format!("{rule}\npath = 1\nreason = \"r\""),
            "path",
            "string",
        ),
    ];
    for (fields, key, problem) in cases {
        let error = error(&exception(&fields));
        assert_eq!(
            error.key.as_deref(),
            Some(format!("exceptions[0].{key}").as_str()),
            "{fields}"
        );
        assert!(
            error.message.contains(problem),
            "{fields}: {}",
            error.message
        );
        assert!(error.line.is_some(), "{fields}");
    }
    assert_eq!(keys("schema-version = 1\nexceptions = 1\n"), ["exceptions"]);
    assert_eq!(
        keys("schema-version = 1\nexceptions = [1]\n"),
        ["exceptions[0]"]
    );
    assert_eq!(keys("schema-version = 1\nrules = 1\n"), ["rules"]);
}

// DES-0001 section 3.2.2, "Exceptions": an exception for an `allow` rule is valid.
#[test]
fn exception_for_an_allow_rule_is_valid() {
    let registry = registry();
    let source = with_head(
        "\"example.no-todo\" = \"allow\"\n[[exceptions]]\nrule = \"example.no-todo\"\n\
         path = \"crates/**\"\nreason = \"r\"\n",
    );
    let config = Config::parse(&source, &registry).expect("valid config");
    assert_eq!(config.exceptions().len(), 1);
}

// DES-0001 section 3.2.2, "Exceptions": `*` stays in one folder; `**` spans folders;
// the glob matches the whole path.
#[test]
fn exception_glob_semantics() {
    let registry = registry();
    let matches = |glob: &str, file: &str| {
        let source = format!(
            "schema-version = 1\n[[exceptions]]\nrule = \"example.no-todo\"\npath = {glob:?}\nreason = \"r\"\n"
        );
        let config = Config::parse(&source, &registry).expect("valid config");
        config.exceptions()[0].matches(file)
    };
    let legacy = "crates/legacy/src/lib.rs";
    assert!(!matches("crates/*", legacy));
    assert!(matches("crates/*/src/lib.rs", legacy));
    assert!(matches("crates/**", legacy));
    assert!(matches("crates/**/lib.rs", legacy));
    assert!(matches("**", legacy));
    assert!(!matches("crates/legacy", legacy), "whole path only");
    assert!(matches(r"crates/\*", "crates/*"));
    assert!(!matches(r"crates/\*", "crates/a"));
}
