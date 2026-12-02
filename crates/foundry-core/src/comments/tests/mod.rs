mod scan;

use std::path::Path;

use super::rules;
use crate::config::Config;
use crate::registry::Registry;
use crate::rule::{CheckContext, Params, RuleError, RuleOutcome};

/// Runs the rule `id` on `root` with its default parameters.
fn run(id: &str, root: &Path) -> Result<RuleOutcome, RuleError> {
    let rules = rules();
    let rule = rules
        .iter()
        .find(|rule| rule.id().as_str() == id)
        .expect("known rule");
    let params = Params::defaults(rule.params());
    let ctx = CheckContext {
        root,
        cargo: "cargo".as_ref(),
        params: &params,
    };
    rule.run(&ctx)
}

// DES-0003 R-001: a folder that cannot be read makes the rule `error`.
#[test]
fn unreadable_root_is_an_error() {
    let dir = tempfile::tempdir().expect("temp dir");
    let error =
        run("comments.max-lines", &dir.path().join("missing")).expect_err("cannot read the root");
    assert!(
        error.reason.starts_with("cannot read `.`: "),
        "{}",
        error.reason
    );
}

// DES-0001 R-007: each rule's example is a valid `foundry.toml` excerpt.
#[test]
fn examples_are_valid_config() {
    let registry = Registry::builtin();
    for rule in registry.rules() {
        let text = format!("schema-version = 1\n{}\n", rule.explanation().example);
        if let Err(errors) = Config::parse(&text, &registry) {
            panic!("{}: {errors:#?}", rule.id());
        }
    }
}
