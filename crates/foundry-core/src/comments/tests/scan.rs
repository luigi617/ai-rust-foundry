use super::super::scan::code_comments;

/// The first line and line count of each code comment in `source`.
fn counts(source: &str) -> Vec<(u32, u32)> {
    code_comments(source)
        .iter()
        .map(|comment| (comment.line, comment.lines))
        .collect()
}

/// The first line of each code comment at the top of `source`.
fn at_top(source: &str) -> Vec<u32> {
    code_comments(source)
        .iter()
        .filter(|comment| comment.at_top)
        .map(|comment| comment.line)
        .collect()
}

// DES-0003 T-002: `//` and `/*` in strings, raw strings and chars are not comments.
#[test]
fn strings_and_chars_are_not_comments() {
    let source = "fn f() {\n    let a = \"// a\n// a\n// a\n// a\n// a\";\n    \
                  let b = r#\"/* b\n\n\n\n */\"#;\n    let c = '/'; let d = 1 /\n2;\n}\n";
    assert!(counts(source).is_empty());
    assert!(counts("let s = b\"/* x */\"; let c = b'/';\n").is_empty());
}

// DES-0003 T-003: doc comments of every kind are left out.
#[test]
fn doc_comments_are_left_out() {
    let lines = |prefix: &str| format!("{prefix} doc\n").repeat(10);
    for source in [
        lines("//!"),
        lines("///"),
        format!("/** doc{}*/\n", "\n".repeat(10)),
        format!("/*! doc{}*/\n", "\n".repeat(10)),
    ] {
        assert!(
            counts(&format!("{source}fn f() {{}}\n")).is_empty(),
            "{source}"
        );
    }
}

// DES-0003 T-004: the cases of section 3.2, "Counting lines".
#[test]
fn lines_are_counted_as_designed() {
    let cases: [(&str, &[(u32, u32)]); 8] = [
        ("// a\n// b\n// c\n// d\nfn f() {}\n", &[(1, 4)]),
        ("// a\n// b\n\n// c\n// d\n", &[(1, 2), (4, 2)]),
        ("/* a\nb\nc\nd */\n", &[(1, 4)]),
        ("let x = 1; // a\n// b\n// c\n// d\n", &[(1, 1), (2, 3)]),
        ("/* a\nb */\n// c\n// d\n// e\n", &[(1, 5)]),
        ("// a\n// b\n// c\n/* d\ne */\n", &[(1, 5)]),
        ("let x = 1; /* a\nb\nc\nd */\n", &[(1, 4)]),
        ("//// a\n//// b\n//// c\n//// d\n", &[(1, 4)]),
    ];
    for (source, expected) in cases {
        assert_eq!(counts(source), expected, "{source:?}");
    }
}

// DES-0003 R-004: a doc comment or code ends a comment; nested block comments are one.
#[test]
fn doc_comments_and_code_end_a_comment() {
    assert_eq!(counts("// a\n/// doc\n// b\n"), [(1, 1), (3, 1)]);
    assert_eq!(counts("// a\nfn f() {}\n// b\n"), [(1, 1), (3, 1)]);
    assert_eq!(counts("/* a /* b */\nc */ // d\n"), [(1, 2)]);
    assert_eq!(
        counts("fn f() {}\r\n// a\r\n// b\r\n\r\n// c\r\n"),
        [(2, 2), (5, 1)]
    );
}

// DES-0003 T-007: only code comments before the first other token are at the top.
#[test]
fn top_of_the_file_ends_at_the_first_other_token() {
    assert_eq!(at_top("// about\nuse std::fs;\n"), [1]);
    assert_eq!(at_top("/* a */ // b\n\n// c\nfn f() {}\n// d\n"), [1, 3]);
    assert!(at_top("#![allow(x)]\n// about\nuse std::fs;\n").is_empty());
    assert!(at_top("//! Docs.\n// about\nuse std::fs;\n").is_empty());
    assert!(at_top("fn f() {}\n// about\n").is_empty());
    assert_eq!(at_top("\u{feff}// about\n"), [1]);
    assert_eq!(at_top("#!/usr/bin/env run\n// about\n"), [2]);
    assert_eq!(at_top("\u{feff}#!/usr/bin/env run\n// about\n"), [2]);
}
