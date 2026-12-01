use std::io::{self, Write};
use std::num::NonZeroU32;

use serde::Serialize;

use super::{SCHEMA_VERSION, write_document};
use crate::{Diagnostic, Report, RuleResult, Summary, UnusedException};

/// Writes a check report as one JSON document. Errors only if writing to `out` fails.
pub fn write_report(report: &Report, out: &mut impl Write) -> io::Result<()> {
    write_document(&JsonReport::new(report), out)
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct JsonReport<'a> {
    schema_version: u32,
    status: &'static str,
    summary: JsonSummary,
    results: Vec<JsonResult<'a>>,
    disabled: Vec<&'static str>,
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
    line: Option<NonZeroU32>,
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
