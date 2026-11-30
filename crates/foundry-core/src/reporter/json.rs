//! The JSON format, output schema version 1 (DES-0001 section 3.2.4).
//!
//! Keys use kebab-case. An optional field with no value is present and set to `null`, and
//! every list is present, possibly empty. The field contract is fixed within schema
//! version 1 (DES-0001 R-054): fields may be added, never removed, renamed or given a new
//! meaning.

use std::io::{self, Write};

use serde::Serialize;

use crate::config::ConfigError;
use crate::engine::{Diagnostic, Report, RuleResult, Summary, UnusedException};

/// The output schema version written as the top-level `schema-version`.
pub const SCHEMA_VERSION: u32 = 1;

/// Writes a check report as one JSON document followed by a newline.
///
/// # Errors
///
/// Returns any error from writing to `out`.
pub fn write_report(report: &Report, out: &mut impl Write) -> io::Result<()> {
    write_document(&JsonReport::new(report), out)
}

/// Writes the config errors that stopped a run as one JSON document with status
/// `config-error`, followed by a newline.
///
/// # Errors
///
/// Returns any error from writing to `out`.
pub fn write_config_errors(errors: &[ConfigError], out: &mut impl Write) -> io::Result<()> {
    let document = JsonConfigErrors {
        schema_version: SCHEMA_VERSION,
        status: "config-error",
        errors: errors.iter().map(JsonConfigError::new).collect(),
    };
    write_document(&document, out)
}

fn write_document(document: &impl Serialize, out: &mut impl Write) -> io::Result<()> {
    serde_json::to_writer_pretty(&mut *out, document)?;
    out.write_all(b"\n")
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct JsonReport<'a> {
    schema_version: u32,
    status: &'static str,
    summary: JsonSummary,
    results: Vec<JsonResult<'a>>,
    disabled: Vec<&'static str>,
    disabled_notes: &'a [&'static str],
    unused_exceptions: Vec<JsonUnusedException<'a>>,
}

impl<'a> JsonReport<'a> {
    fn new(report: &'a Report) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            status: report.status().as_str(),
            summary: report.summary().into(),
            results: report.results().iter().map(JsonResult::new).collect(),
            disabled: report.disabled().iter().map(|id| id.as_str()).collect(),
            disabled_notes: report.disabled_notes(),
            unused_exceptions: report
                .unused_exceptions()
                .iter()
                .map(JsonUnusedException::new)
                .collect(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct JsonSummary {
    passed: usize,
    failed: usize,
    error: usize,
    not_run: usize,
}

impl From<Summary> for JsonSummary {
    fn from(summary: Summary) -> Self {
        Self {
            passed: summary.passed,
            failed: summary.failed,
            error: summary.error,
            not_run: summary.not_run,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct JsonResult<'a> {
    rule: &'static str,
    level: &'static str,
    status: &'static str,
    error: Option<&'a str>,
    error_help: Option<&'a str>,
    notes: &'a [String],
    diagnostics: Vec<JsonDiagnostic<'a>>,
}

impl<'a> JsonResult<'a> {
    fn new(result: &'a RuleResult) -> Self {
        let error = result.error();
        Self {
            rule: result.rule().as_str(),
            level: result.level().as_str(),
            status: result.status().as_str(),
            error: error.map(|e| e.reason.as_str()),
            error_help: error.and_then(|e| e.help.as_deref()),
            notes: result.notes(),
            diagnostics: result
                .diagnostics()
                .iter()
                .map(JsonDiagnostic::new)
                .collect(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct JsonDiagnostic<'a> {
    rule: &'static str,
    level: &'static str,
    message: &'a str,
    location: Option<JsonLocation<'a>>,
    help: Option<&'a str>,
    output: Option<&'a str>,
    excepted: Option<JsonExcepted<'a>>,
}

impl<'a> JsonDiagnostic<'a> {
    fn new(diagnostic: &'a Diagnostic) -> Self {
        Self {
            rule: diagnostic.rule.as_str(),
            level: diagnostic.level.as_str(),
            message: &diagnostic.message,
            location: diagnostic.location.as_ref().map(|location| JsonLocation {
                file: &location.file,
                line: location.line,
            }),
            help: diagnostic.help.as_deref(),
            output: diagnostic.output.as_deref(),
            excepted: diagnostic.excepted.as_ref().map(|excepted| JsonExcepted {
                reason: &excepted.reason,
                index: excepted.index,
            }),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct JsonLocation<'a> {
    file: &'a str,
    line: Option<u32>,
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct JsonExcepted<'a> {
    reason: &'a str,
    index: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct JsonUnusedException<'a> {
    index: usize,
    rule: &'static str,
    path: &'a str,
    reason: &'a str,
}

impl<'a> JsonUnusedException<'a> {
    fn new(exception: &'a UnusedException) -> Self {
        Self {
            index: exception.index,
            rule: exception.rule.as_str(),
            path: &exception.path,
            reason: &exception.reason,
        }
    }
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
struct JsonConfigError<'a> {
    file: Option<&'a str>,
    line: Option<u32>,
    column: Option<u32>,
    key: Option<&'a str>,
    message: &'a str,
    help: Option<&'a str>,
}

impl<'a> JsonConfigError<'a> {
    fn new(error: &'a ConfigError) -> Self {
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
