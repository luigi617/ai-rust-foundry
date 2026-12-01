use super::{config_error, design_report, human_text, no_workspace, text};
use crate::config::ConfigError;
use crate::reporter::human;
use crate::rule::{Location, Problem};
use crate::test_support::{fails, finds, problem, run, running};

// DES-0001 R-027 and the human example of section 3.2.2, "Output", with results in
// rule-ID order.
#[test]
fn human_report_follows_the_design_layout() {
    let expected = "\
ERROR  example.external-tool  (deny)  could not run `some-tool`: not installed
  help: Install `some-tool` and run again.
  more: cargo foundry explain example.external-tool
PASS   example.max-size       (warn)
FAIL   example.no-todo        (deny)  1 violation, 1 excepted
  deny: `TODO` comment left in code
    --> crates/app/src/main.rs:14
    help: finish the work or open an issue and remove the comment
  excepted: `TODO` comment left in code
    --> crates/legacy/src/lib.rs:9
    reason: Migration tracked in #12 (exception #0)
  more: cargo foundry explain example.no-todo
disabled: (none)

Result: FAILED. deny: 1 failed, 1 error.
";
    assert_eq!(human_text(&design_report(), false), expected);
}

// DES-0001 R-009: human config errors show file, line, column, key, message and help.
#[test]
fn config_errors_human_show_location_key_and_help() {
    let errors = [
        config_error(
            Some(r#"rules."t.x""#),
            "unknown rule ID `t.x`",
            Some("known rule IDs: t.a"),
        ),
        ConfigError {
            line: None,
            column: None,
            ..config_error(None, "`foundry.toml` is not valid UTF-8", None)
        },
        no_workspace(),
    ];
    let expected = "\
error: unknown rule ID `t.x`
  --> foundry.toml:6:1
  key: rules.\"t.x\"
  help: known rule IDs: t.a
error: `foundry.toml` is not valid UTF-8
  --> foundry.toml
error: no Cargo workspace found
  could not find `Cargo.toml`

Result: CONFIG ERROR. 3 errors.
";
    let human =
        |errors: &[ConfigError], color| text(|out| human::write_config_errors(errors, color, out));
    assert_eq!(human(&errors, false), expected);
    assert!(human(&errors[..1], true).starts_with("\x1b[31merror\x1b[0m: unknown rule ID"));
}

// DES-0001 section 3.2.2, "Output": multi-line text stays under its line, and no line
// ends in spaces, even for empty text or text that starts with a blank line.
#[test]
fn multi_line_text_is_indented_under_its_line() {
    let rules = vec![
        running("t.a", |_| {
            fails("could not run `x`\nstderr:\nerror: y", Some("one\ntwo"))
        }),
        running("t.b", |_| {
            finds(vec![Problem {
                message: "first\nsecond".to_owned(),
                location: Some(Location {
                    file: "x.rs".to_owned(),
                    line: None,
                }),
                help: None,
                output: Some("out 1\n\nout 2".to_owned()),
            }])
        }),
        running("t.c", |_| {
            finds(vec![Problem {
                help: Some(String::new()),
                ..problem("third", "y.rs", 1)
            }])
        }),
        running("t.d", |_| fails("could not run", Some("\nafter blank"))),
    ];
    let text = human_text(&run(rules, ""), false);
    assert_eq!(
        text,
        "\
ERROR  t.a  (deny)  could not run `x`
  stderr:
  error: y
  help: one
    two
  more: cargo foundry explain t.a
FAIL   t.b  (deny)  1 violation
  deny: first
    second
    --> x.rs
    out 1

    out 2
  more: cargo foundry explain t.b
FAIL   t.c  (deny)  1 violation
  deny: third
    --> y.rs:1
    help:
  more: cargo foundry explain t.c
ERROR  t.d  (deny)  could not run
  help:
    after blank
  more: cargo foundry explain t.d
disabled: (none)

Result: FAILED. deny: 2 failed, 2 errors.
"
    );
    assert!(text.lines().all(|line| !line.ends_with(' ')));
}
