mod errors;
mod exceptions;
mod load;
mod rules;
mod schema;

use std::borrow::Cow;

use super::{Config, ConfigError};
use crate::registry::Registry;
use crate::rule::{Level, Param, ParamValue, RuleId};
use crate::test_support::{self, Fake, fake};

/// `example.max-size` (warn; `limit = 500`, `name = "main"`, `strict = false`) and
/// `example.no-todo` (deny, no parameters).
fn registry() -> Registry {
    let param = |name, default| Param { name, default };
    test_support::registry(vec![
        fake("example.no-todo"),
        Fake {
            default_level: Level::Warn,
            params: vec![
                param("limit", ParamValue::Integer(500)),
                param("name", ParamValue::String(Cow::Borrowed("main"))),
                param("strict", ParamValue::Boolean(false)),
            ],
            ..fake("example.max-size")
        },
    ])
}

const HEAD: &str = "schema-version = 1\n\n[rules]\n";

fn with_head(rest: &str) -> String {
    format!("{HEAD}{rest}")
}

fn errors(source: &str) -> Vec<ConfigError> {
    match Config::parse(source, &registry()) {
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

fn param(config: &Config<'_>, id: &'static str, name: &str) -> Option<ParamValue> {
    config.rule(RuleId::new(id))?.params.get(name).cloned()
}
