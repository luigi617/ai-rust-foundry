use std::io::{self, Write};

use serde::Serialize;

use super::{SCHEMA_VERSION, write_document};
use crate::config::ConfigError;

/// Writes config errors as one `config-error` JSON document.
/// Errors only if writing to `out` fails.
pub fn write_config_errors(errors: &[ConfigError], out: &mut impl Write) -> io::Result<()> {
    let document = JsonConfigErrors {
        schema_version: SCHEMA_VERSION,
        status: "config-error",
        errors: errors.iter().map(JsonConfigError::new).collect(),
    };
    write_document(&document, out)
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct JsonConfigErrors<'a> {
    schema_version: u32,
    status: &'static str,
    errors: Vec<JsonConfigError<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) struct JsonConfigError<'a> {
    file: Option<&'a str>,
    line: Option<u32>,
    column: Option<u32>,
    key: Option<&'a str>,
    message: &'a str,
    help: Option<&'a str>,
}

impl<'a> JsonConfigError<'a> {
    pub(super) fn new(error: &'a ConfigError) -> Self {
        Self {
            file: error.file.as_deref(),
            line: error.line,
            column: error.column,
            key: error.key.as_deref(),
            message: &error.message,
            help: error.help.as_deref(),
        }
    }
}
