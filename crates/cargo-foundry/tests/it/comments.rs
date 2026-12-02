use std::fs;

use serde_json::{Value, json};

use crate::support::{Fixture, binary, result};

/// A 4-line code comment.
const LONG: &str = "// a\n// b\n// c\n// d\n";

/// `cargo foundry check --format json` with the built-in rules, expecting `code`.
fn check(fixture: &Fixture, code: i32) -> Value {
    let output = fixture
        .binary(&["check", "--format", "json"])
        .output()
        .expect("run the binary");
    let stdout = String::from_utf8(output.stdout).expect("UTF-8 stdout");
    assert_eq!(output.status.code(), Some(code), "{stdout}");
    serde_json::from_str(&stdout).expect("one JSON document")
}

/// `file:line message` for each problem of `rule` that is not excepted.
fn problems(report: &Value, rule: &str) -> Vec<String> {
    result(report, rule)["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .filter(|diagnostic| diagnostic["excepted"].is_null())
        .map(|diagnostic| {
            let location = &diagnostic["location"];
            format!(
                "{}:{} {}",
                location["file"].as_str().expect("file"),
                location["line"],
                diagnostic["message"].as_str().expect("message")
            )
        })
        .collect()
}

// DES-0003 T-001: `<root>/target/`, folders starting with `.` and symbolic links are
// skipped; a nested `target/` is checked. Links are made only on Unix, because Windows
// needs extra rights to make them.
#[test]
fn files_under_the_root_are_checked() {
    let fixture = Fixture::new();
    for file in [
        "ws/src/a.rs",
        "ws/target/b.rs",
        "ws/.git/c.rs",
        "ws/x/target/d.rs",
        "elsewhere/e.rs",
    ] {
        fixture.write(file, &format!("fn f() {{}}\n{LONG}"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(fixture.path("elsewhere"), fixture.path("ws/linked")).expect("link folder");
        symlink(
            fixture.path("ws/src/a.rs"),
            fixture.path("ws/src/linked.rs"),
        )
        .expect("link file");
    }
    let report = check(&fixture, 1);
    assert_eq!(
        problems(&report, "comments.max-lines"),
        [
            "src/a.rs:2 comment has 4 lines; the limit is 3",
            "x/target/d.rs:2 comment has 4 lines; the limit is 3",
        ]
    );
}

// DES-0003 T-002: comment markers in strings, raw strings and chars are not comments.
#[test]
fn strings_are_not_comments() {
    let fixture = Fixture::new();
    fixture.write(
        "ws/src/a.rs",
        "fn f() {\n    let a = \"// a\n// a\n// a\n// a\n// a\";\n    \
         let b = r#\"/* b\n\n\n\n */\"#;\n    let c = '/'; let d = 1 /\n2;\n}\n",
    );
    let report = check(&fixture, 0);
    for rule in ["comments.file-header", "comments.max-lines"] {
        assert_eq!(result(&report, rule)["status"], "passed", "{report:#}");
    }
}

// DES-0003 T-003: 10 lines of each kind of doc comment are no problem.
#[test]
fn doc_comments_are_not_reported() {
    let fixture = Fixture::new();
    let ten = |prefix: &str| format!("{prefix} doc\n").repeat(10);
    fixture.write("ws/src/a.rs", &format!("{}fn f() {{}}\n", ten("//!")));
    fixture.write("ws/src/b.rs", &format!("{}fn f() {{}}\n", ten("///")));
    let block = |open: &str| format!("{open} doc{}*/\nfn f() {{}}\n", "\n".repeat(9));
    fixture.write("ws/src/c.rs", &block("/**"));
    fixture.write("ws/src/d.rs", &block("/*!"));
    let report = check(&fixture, 0);
    for rule in ["comments.file-header", "comments.max-lines"] {
        assert_eq!(result(&report, rule)["status"], "passed", "{report:#}");
    }
}

// DES-0003 T-004: the cases of section 3.2, "Counting lines", each in its own file. With
// `limit = 1` every comment of 2 or more lines is reported with its count; the 1-line
// trailing comment of `c3` is not, and the unit tests in foundry-core count it.
#[test]
fn lines_are_counted_as_designed() {
    let fixture = Fixture::with_config(
        "schema-version = 1\n[rules]\n\"comments.max-lines\" = { level = \"deny\", limit = 1 }\n",
    );
    let cases = [
        LONG,
        "// a\n// b\n\n// c\n// d\n",
        "/* a\nb\nc\nd */\n",
        "let x = 1; // a\n// b\n// c\n// d\n",
        "/* a\nb */\n// c\n// d\n// e\n",
        "// a\n// b\n// c\n/* d\ne */\n",
        "let x = 1; /* a\nb\nc\nd */\n",
        "//// a\n//// b\n//// c\n//// d\n",
    ];
    for (index, case) in cases.iter().enumerate() {
        fixture.write(
            &format!("ws/src/c{index}.rs"),
            &format!("fn f() {{\n{case}}}\n"),
        );
    }
    let report = check(&fixture, 1);
    let line = |file: &str, line: u32, lines: u32| {
        format!("src/{file}.rs:{line} comment has {lines} lines; the limit is 1")
    };
    assert_eq!(
        problems(&report, "comments.max-lines"),
        [
            line("c0", 2, 4),
            line("c1", 2, 2),
            line("c1", 5, 2),
            line("c2", 2, 4),
            line("c3", 3, 3),
            line("c4", 2, 5),
            line("c5", 2, 5),
            line("c6", 2, 4),
            line("c7", 2, 4),
        ]
    );
}

// DES-0003 T-005: a 3-line comment passes; a 4-line one at line 7 is one problem there,
// with the message and help of section 3.2.
#[test]
fn comments_over_the_limit_are_reported() {
    let fixture = Fixture::new();
    fixture.write(
        "ws/src/a.rs",
        &format!("fn f() {{}}\n// a\n// b\n// c\nfn g() {{}}\n\n{LONG}fn h() {{}}\n"),
    );
    let report = check(&fixture, 1);
    let result = result(&report, "comments.max-lines");
    assert_eq!(
        result["diagnostics"],
        json!([{
            "rule": "comments.max-lines",
            "level": "deny",
            "message": "comment has 4 lines; the limit is 3",
            "location": { "file": "src/a.rs", "line": 7 },
            "help": "Say it in 3 lines or fewer, or let the code say it: a clearer name or a \
                     smaller function.",
            "output": null,
            "excepted": null,
        }])
    );
}

// DES-0003 T-006: `limit` defaults to 3, a larger `limit` lets a longer comment pass,
// and `limit = 0` makes the rule `error`.
#[test]
fn limit_parameter() {
    let output = binary(&["explain", "comments.max-lines", "--format", "json"])
        .output()
        .expect("run the binary");
    let document: Value = serde_json::from_slice(&output.stdout).expect("one JSON document");
    assert_eq!(
        document["parameters"],
        json!([{ "name": "limit", "type": "integer", "default": 3 }])
    );

    let source = "fn f() {}\n// a\n// b\n// c\n// d\n// e\n";
    let fixture = Fixture::new();
    fixture.write("ws/src/a.rs", source);
    let report = check(&fixture, 1);
    assert_eq!(
        problems(&report, "comments.max-lines"),
        ["src/a.rs:2 comment has 5 lines; the limit is 3"]
    );

    let with_limit = |limit: i64| {
        Fixture::with_config(&format!(
            "schema-version = 1\n[rules]\n\"comments.max-lines\" = {{ level = \"deny\", \
             limit = {limit} }}\n"
        ))
    };
    let fixture = with_limit(5);
    fixture.write("ws/src/a.rs", source);
    let report = check(&fixture, 0);
    assert_eq!(result(&report, "comments.max-lines")["status"], "passed");

    let report = check(&with_limit(0), 1);
    let result = result(&report, "comments.max-lines");
    assert_eq!(result["status"], "error", "{report:#}");
    assert_eq!(result["error"], "`limit` is 0, so no comment can pass");
}

// DES-0003 T-007: only a code comment before the first other token is reported; an
// inner attribute, a `//!` doc comment or an item ends the top of the file.
#[test]
fn comments_at_the_top_of_a_file_are_reported() {
    let fixture = Fixture::new();
    fixture.write("ws/src/a.rs", "// about\nuse std::fs;\n");
    fixture.write("ws/src/b.rs", "#![allow(x)]\n// about\nuse std::fs;\n");
    fixture.write("ws/src/c.rs", "//! Docs.\n// about\nuse std::fs;\n");
    fixture.write("ws/src/d.rs", "fn f() {}\n// about\n");
    let report = check(&fixture, 1);
    assert_eq!(
        problems(&report, "comments.file-header"),
        ["src/a.rs:1 comment at the top of the file"]
    );
    assert_eq!(
        result(&report, "comments.file-header")["diagnostics"][0]["help"],
        "Remove it. If it documents the module, make it a `//!` doc comment."
    );
}

// DES-0003 T-008: a file that is not valid UTF-8 is one problem at that file, which an
// exception can cover.
#[test]
fn invalid_utf8_is_one_problem_that_can_be_excepted() {
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.path("ws/src")).expect("create folder");
    fs::write(fixture.path("ws/src/bad.rs"), b"fn f() {}\n// \xff\xfe\n").expect("write");
    let report = check(&fixture, 1);
    for rule in ["comments.file-header", "comments.max-lines"] {
        assert_eq!(
            problems(&report, rule),
            ["src/bad.rs:null file is not valid UTF-8"]
        );
    }

    let exception = |rule: &str| {
        format!("[[exceptions]]\nrule = \"{rule}\"\npath = \"src/bad.rs\"\nreason = \"Legacy.\"\n")
    };
    fixture.write_config(&format!(
        "schema-version = 1\n{}{}",
        exception("comments.file-header"),
        exception("comments.max-lines")
    ));
    let report = check(&fixture, 0);
    for rule in ["comments.file-header", "comments.max-lines"] {
        let result = result(&report, rule);
        assert_eq!(result["status"], "passed", "{report:#}");
        assert_eq!(result["diagnostics"][0]["excepted"]["reason"], "Legacy.");
    }
}

// DES-0003 T-009: without `foundry.toml` both rules run at `deny` and a long header
// comment fails both.
#[test]
fn both_rules_default_to_deny() {
    let fixture = Fixture::new();
    fixture.write("ws/src/a.rs", &format!("{LONG}fn f() {{}}\n"));
    let report = check(&fixture, 1);
    assert_eq!(report["status"], "failed");
    for (rule, message) in [
        ("comments.file-header", "comment at the top of the file"),
        ("comments.max-lines", "comment has 4 lines; the limit is 3"),
    ] {
        let result = result(&report, rule);
        assert_eq!(result["level"], "deny");
        assert_eq!(result["status"], "failed");
        assert_eq!(problems(&report, rule), [format!("src/a.rs:1 {message}")]);
    }
}

// DES-0001 R-007: `explain` prints every part for each built-in rule.
#[test]
fn builtin_rules_are_explained() {
    for rule in ["comments.file-header", "comments.max-lines"] {
        let output = binary(&["explain", rule, "--format", "json"])
            .output()
            .expect("run the binary");
        assert_eq!(output.status.code(), Some(0));
        let document: Value = serde_json::from_slice(&output.stdout).expect("one JSON document");
        assert_eq!(document["default-level"], "deny");
        for part in ["purpose", "fix", "limits", "example"] {
            let text = document[part].as_str().unwrap_or_default();
            assert!(!text.trim().is_empty(), "{rule}: no {part}");
        }
    }
}
