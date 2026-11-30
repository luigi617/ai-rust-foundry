//! The human format (DES-0001 section 3.2.4).
//!
//! This format is meant for reading and is not a stable interface; tools use the JSON
//! format. One line per rule result gives its status, rule ID and level, followed by its
//! diagnostics, notes and a pointer to `cargo foundry explain`. The disabled rules, the
//! unused exceptions and a final `Result:` line close the report.
//!
//! Terminal color is the only content that depends on the environment. The caller decides
//! whether to use it, see [`color_enabled`](super::color_enabled).

use std::io::{self, Write};

use crate::config::ConfigError;
use crate::engine::{Diagnostic, OverallStatus, Report, RuleResult, Status};
use crate::rule::EnabledLevel;

/// The width of the status column, enough for the longest label (`ERROR`) and two
/// spaces.
const STATUS_WIDTH: usize = 7;

/// Writes a check report.
///
/// # Errors
///
/// Returns any error from writing to `out`.
pub fn write_report(report: &Report, color: bool, out: &mut impl Write) -> io::Result<()> {
    let paint = Paint(color);
    let width = report
        .results()
        .iter()
        .map(|result| result.rule().as_str().len())
        .max()
        .unwrap_or(0);
    for result in report.results() {
        write_result(out, paint, width, result)?;
    }

    write!(out, "disabled: ")?;
    if report.disabled().is_empty() {
        writeln!(out, "(none)")?;
    } else {
        let ids: Vec<&str> = report.disabled().iter().map(|id| id.as_str()).collect();
        writeln!(out, "{}", ids.join(", "))?;
    }
    for note in report.disabled_notes() {
        write_text(out, "  note: ", "    ", note)?;
    }

    if !report.unused_exceptions().is_empty() {
        writeln!(out, "unused exceptions:")?;
        for exception in report.unused_exceptions() {
            writeln!(
                out,
                "  exception #{}: {} `{}`",
                exception.index, exception.rule, exception.path
            )?;
            write_text(out, "    reason: ", "      ", &exception.reason)?;
        }
    }

    writeln!(out)?;
    write_result_line(out, paint, report)
}

/// Writes the config errors that stopped a run, each with its location, key and help.
///
/// # Errors
///
/// Returns any error from writing to `out`.
pub fn write_config_errors(
    errors: &[ConfigError],
    color: bool,
    out: &mut impl Write,
) -> io::Result<()> {
    let paint = Paint(color);
    for error in errors {
        write_text(
            out,
            &format!("{}: ", paint.red("error")),
            "  ",
            &error.message,
        )?;
        if let Some(file) = &error.file {
            let position = match (error.line, error.column) {
                (Some(line), Some(column)) => format!(":{line}:{column}"),
                (Some(line), None) => format!(":{line}"),
                (None, _) => String::new(),
            };
            writeln!(out, "  --> {file}{position}")?;
        }
        if let Some(key) = &error.key {
            writeln!(out, "  key: {key}")?;
        }
        if let Some(help) = &error.help {
            write_text(out, "  help: ", "    ", help)?;
        }
    }
    writeln!(out)?;
    writeln!(
        out,
        "Result: {}. {}.",
        paint.red("CONFIG ERROR"),
        count(errors.len(), "error", "errors")
    )
}

fn write_result(
    out: &mut impl Write,
    paint: Paint,
    width: usize,
    result: &RuleResult,
) -> io::Result<()> {
    let status = result.status();
    let (label, painted) = match status {
        Status::Passed => ("PASS", paint.green("PASS")),
        Status::Failed => ("FAIL", paint.red("FAIL")),
        Status::Error => ("ERROR", paint.red("ERROR")),
        Status::NotRun => ("SKIP", paint.yellow("SKIP")),
    };
    let head = format!(
        "{painted}{:pad$}{:<width$}  ({})",
        "",
        result.rule().as_str(),
        result.level(),
        pad = STATUS_WIDTH - label.len(),
    );

    let diagnostics = result.diagnostics();
    let excepted = diagnostics.iter().filter(|d| d.excepted.is_some()).count();
    let active = diagnostics.len() - excepted;
    let suffix = match status {
        Status::Passed if excepted == 0 => String::new(),
        Status::Passed => count(excepted, "excepted", "excepted"),
        Status::Failed if excepted == 0 => count(active, "violation", "violations"),
        Status::Failed => format!(
            "{}, {}",
            count(active, "violation", "violations"),
            count(excepted, "excepted", "excepted")
        ),
        Status::Error => result
            .error()
            .map(|error| error.reason.clone())
            .unwrap_or_default(),
        Status::NotRun => "not run".to_owned(),
    };
    if suffix.is_empty() {
        writeln!(out, "{head}")?;
    } else {
        write_text(out, &format!("{head}  "), "  ", &suffix)?;
    }

    if let Some(help) = result.error().and_then(|error| error.help.as_deref()) {
        write_text(out, "  help: ", "    ", help)?;
    }
    for diagnostic in diagnostics {
        write_diagnostic(out, paint, diagnostic)?;
    }
    for note in result.notes() {
        write_text(out, "  note: ", "    ", note)?;
    }
    if status != Status::Passed {
        writeln!(out, "  more: cargo foundry explain {}", result.rule())?;
    }
    Ok(())
}

fn write_diagnostic(out: &mut impl Write, paint: Paint, diagnostic: &Diagnostic) -> io::Result<()> {
    let label = match (&diagnostic.excepted, diagnostic.level) {
        (Some(_), _) => "excepted".to_owned(),
        (None, EnabledLevel::Deny) => paint.red("deny"),
        (None, EnabledLevel::Warn) => paint.yellow("warn"),
    };
    write_text(out, &format!("  {label}: "), "    ", &diagnostic.message)?;
    if let Some(location) = &diagnostic.location {
        match location.line {
            Some(line) => writeln!(out, "    --> {}:{line}", location.file)?,
            None => writeln!(out, "    --> {}", location.file)?,
        }
    }
    if let Some(help) = &diagnostic.help {
        write_text(out, "    help: ", "      ", help)?;
    }
    if let Some(output) = &diagnostic.output {
        // Captured tool text is printed as the rule prepared it, only indented.
        for line in output.lines() {
            write_line(out, "    ", line)?;
        }
    }
    if let Some(excepted) = &diagnostic.excepted {
        let reason = format!("{} (exception #{})", excepted.reason, excepted.index);
        write_text(out, "    reason: ", "      ", &reason)?;
    }
    Ok(())
}

/// Writes `Result: <STATUS>.` and, for each level, the number of results that failed,
/// errored or did not run.
fn write_result_line(out: &mut impl Write, paint: Paint, report: &Report) -> io::Result<()> {
    let status = match report.status() {
        OverallStatus::Passed => paint.green("PASSED"),
        OverallStatus::Failed => paint.red("FAILED"),
        OverallStatus::Incomplete => paint.yellow("INCOMPLETE"),
    };
    write!(out, "Result: {status}.")?;
    for level in [EnabledLevel::Deny, EnabledLevel::Warn] {
        let at_level = |status: Status| {
            report
                .results()
                .iter()
                .filter(|r| r.level() == level && r.status() == status)
                .count()
        };
        let parts: Vec<String> = [
            (at_level(Status::Failed), "failed", "failed"),
            (at_level(Status::Error), "error", "errors"),
            (at_level(Status::NotRun), "not run", "not run"),
        ]
        .into_iter()
        .filter(|&(n, _, _)| n > 0)
        .map(|(n, one, many)| count(n, one, many))
        .collect();
        if !parts.is_empty() {
            write!(out, " {level}: {}.", parts.join(", "))?;
        }
    }
    writeln!(out)
}

/// Writes `text` after `first`, putting each further line of a multi-line text on its
/// own line after `indent`. An empty first line drops the trailing spaces of `first`,
/// so no line ends in spaces.
fn write_text(out: &mut impl Write, first: &str, indent: &str, text: &str) -> io::Result<()> {
    let mut lines = text.lines();
    match lines.next() {
        Some(line) if !line.is_empty() => writeln!(out, "{first}{line}")?,
        _ => writeln!(out, "{}", first.trim_end())?,
    }
    for line in lines {
        write_line(out, indent, line)?;
    }
    Ok(())
}

/// Writes one indented line; an empty line gets no indent, so no line ends in spaces.
fn write_line(out: &mut impl Write, indent: &str, line: &str) -> io::Result<()> {
    if line.is_empty() {
        writeln!(out)
    } else {
        writeln!(out, "{indent}{line}")
    }
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Wraps text in ANSI color codes when color is enabled.
#[derive(Clone, Copy)]
struct Paint(bool);

impl Paint {
    fn red(self, text: &str) -> String {
        self.paint("31", text)
    }

    fn green(self, text: &str) -> String {
        self.paint("32", text)
    }

    fn yellow(self, text: &str) -> String {
        self.paint("33", text)
    }

    fn paint(self, code: &str, text: &str) -> String {
        if self.0 {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_owned()
        }
    }
}
