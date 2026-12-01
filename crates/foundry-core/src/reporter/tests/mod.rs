mod formats;
mod human_output;
mod json_output;
mod policy_diff_output;

use serde_json::Value;

use super::{human, json};
use crate::Report;
use crate::config::ConfigError;
use crate::rule::{Level, Problem};
use crate::test_support::{Fake, fails, fake, finds, problem, run, running};

fn text(write: impl FnOnce(&mut Vec<u8>) -> std::io::Result<()>) -> String {
    let mut out = Vec::new();
    write(&mut out).expect("write to a Vec");
    String::from_utf8(out).expect("UTF-8")
}

fn json_text(report: &Report) -> String {
    text(|out| json::write_report(report, out))
}

fn human_text(report: &Report, color: bool) -> String {
    text(|out| human::write_report(report, color, out))
}

/// Parses the output as exactly one JSON value: trailing content is an error.
fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|err| panic!("not one JSON document: {err}"))
}

/// The made-up rules of the DES-0001 "Output" example.
fn design_rules() -> Vec<Fake> {
    vec![
        running("example.external-tool", |_| {
            fails(
                "could not run `some-tool`: not installed",
                Some("Install `some-tool` and run again."),
            )
        }),
        Fake {
            default_level: Level::Warn,
            ..fake("example.max-size")
        },
        running("example.no-todo", |_| {
            let todo = "`TODO` comment left in code";
            finds(vec![
                Problem {
                    help: Some(
                        "finish the work or open an issue and remove the comment".to_owned(),
                    ),
                    ..problem(todo, "crates/app/src/main.rs", 14)
                },
                problem(todo, "crates/legacy/src/lib.rs", 9),
            ])
        }),
    ]
}

const DESIGN_CONFIG: &str = r#"
[[exceptions]]
rule = "example.no-todo"
path = "crates/legacy/**"
reason = "Migration tracked in #12"
"#;

fn design_report() -> Report {
    run(design_rules(), DESIGN_CONFIG)
}

fn config_error(key: Option<&str>, message: &str, help: Option<&str>) -> ConfigError {
    ConfigError {
        file: Some("foundry.toml".to_owned()),
        line: Some(6),
        column: Some(1),
        key: key.map(str::to_owned),
        message: message.to_owned(),
        help: help.map(str::to_owned),
    }
}

fn no_workspace() -> ConfigError {
    ConfigError {
        file: None,
        line: None,
        column: None,
        key: None,
        message: "no Cargo workspace found\ncould not find `Cargo.toml`".to_owned(),
        help: None,
    }
}
