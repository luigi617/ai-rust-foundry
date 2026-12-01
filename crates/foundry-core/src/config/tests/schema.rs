use super::{HEAD, error, keys, with_head};

// DES-0001 R-008, R-009, R-010: invalid TOML is reported on its own.
#[test]
fn toml_syntax_error_is_reported_on_its_own() {
    let error = error("schema-version = 1\ncolor = \n\"x.y\" = \"deny\"\n");
    assert_eq!(error.file.as_deref(), Some("foundry.toml"));
    assert_eq!(error.key, None);
    assert_eq!(error.line, Some(2));
    assert!(error.column.is_some());
    assert!(
        error.message.starts_with("invalid TOML"),
        "{}",
        error.message
    );
}

// DES-0001 R-008, R-009: `schema-version` missing or not `1`.
#[test]
fn bad_schema_version() {
    let missing = error("[rules]\n");
    assert_eq!(missing.key.as_deref(), Some("schema-version"));
    assert_eq!((missing.line, missing.column), (None, None));

    let string = error("schema-version = \"1\"\n");
    assert_eq!(string.key.as_deref(), Some("schema-version"));
    assert!(string.message.contains("integer"), "{}", string.message);
    assert_eq!((string.line, string.column), (Some(1), Some(18)));

    let two = error("schema-version = 2\n");
    assert_eq!(two.key.as_deref(), Some("schema-version"));
    assert!(two.message.contains('2'), "{}", two.message);
}

// DES-0001 R-008, R-009: unknown keys, including unknown top-level keys such as an old
// rule config section.
#[test]
fn unknown_keys() {
    let top = error(&format!("color = true\n{HEAD}"));
    assert_eq!(top.key.as_deref(), Some("color"));
    assert_eq!(top.file.as_deref(), Some("foundry.toml"));
    assert_eq!((top.line, top.column), (Some(1), Some(1)));
    assert_eq!(
        top.help.as_deref(),
        Some("known top-level keys: schema-version, rules, exceptions")
    );
    assert_eq!(
        keys(&with_head("[architecture]\nboundaries = []\n")),
        ["architecture"]
    );
    assert_eq!(
        keys(&with_head(
            "[[exceptions]]\nrule = \"example.no-todo\"\npath = \"a\"\nreason = \"r\"\nnote = \"n\"\n"
        )),
        ["exceptions[0].note"]
    );
}
