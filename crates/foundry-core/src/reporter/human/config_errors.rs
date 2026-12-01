use std::io::{self, Write};

use super::text::{Paint, count, write_text};
use crate::config::ConfigError;

/// Writes the config errors that stopped a run. Errors only if writing to `out` fails.
pub fn write_config_errors(
    errors: &[ConfigError],
    color: bool,
    out: &mut impl Write,
) -> io::Result<()> {
    let paint = Paint(color);
    write_errors(errors, paint, out)?;
    writeln!(out)?;
    writeln!(
        out,
        "Result: {}. {}.",
        paint.red("CONFIG ERROR"),
        count(errors.len(), "error", "errors")
    )
}

/// Writes each error with its file, position, key and help.
pub(super) fn write_errors(
    errors: &[ConfigError],
    paint: Paint,
    out: &mut impl Write,
) -> io::Result<()> {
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
    Ok(())
}
