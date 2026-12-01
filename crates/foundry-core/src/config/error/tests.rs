use super::*;

// DES-0001 R-009: key paths and positions in config errors.
#[test]
fn key_paths_follow_the_design_format() {
    let root = KeyPath::default();
    assert_eq!(root.key("schema-version").to_string(), "schema-version");
    assert_eq!(
        root.key("rules")
            .key("example.max-size")
            .key("level")
            .to_string(),
        r#"rules."example.max-size".level"#
    );
    assert_eq!(
        root.key("exceptions").index(2).key("reason").to_string(),
        "exceptions[2].reason"
    );
}

// DES-0001 R-009: key paths and positions in config errors.
#[test]
fn other_keys_are_quoted_with_basic_string_escapes() {
    let root = KeyPath::default();
    assert_eq!(root.key("").to_string(), r#""""#);
    assert_eq!(root.key("a b").to_string(), r#""a b""#);
    assert_eq!(root.key("q\"\\").to_string(), r#""q\"\\""#);
    assert_eq!(root.key("t\tn\n\u{1}").to_string(), r#""t\tn\n\u0001""#);
    assert_eq!(root.key("café").to_string(), r#""café""#);
}

// DES-0001 R-009: key paths and positions in config errors.
#[test]
fn columns_count_unicode_characters() {
    let source = "a = 1\nné = \"x\"\n";
    assert_eq!(line_column(source, 0), (1, 1));
    let offset = source.rfind('=').expect("second `=`");
    assert_eq!(line_column(source, offset), (2, 4));
}
