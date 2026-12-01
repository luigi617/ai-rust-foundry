use std::io::{self, Write};

use super::config_errors::write_errors;
use super::text::{Paint, count, write_text};
use crate::{DiffStatus, PolicyDiff};

/// Writes a policy diff (DES-0002 section 3.2, "Output"): each weaker change with its
/// line, the notes, the errors when the comparison did not run, and the result.
/// Errors only if writing to `out` fails.
pub fn write_policy_diff(diff: &PolicyDiff, color: bool, out: &mut impl Write) -> io::Result<()> {
    let paint = Paint(color);
    for change in diff.changes() {
        write_text(
            out,
            &format!("{}  ", paint.red("WEAKER")),
            "  ",
            &change.message,
        )?;
        let line = change
            .line
            .map(|line| format!(":{line}"))
            .unwrap_or_default();
        let base = if change.base { " (base)" } else { "" };
        writeln!(out, "  --> {}{line}{base}", change.file())?;
    }
    for note in diff.notes() {
        write_text(out, "note: ", "  ", note)?;
    }
    write_errors(diff.errors(), paint, out)?;
    if !diff.changes().is_empty() || !diff.notes().is_empty() || !diff.errors().is_empty() {
        writeln!(out)?;
    }
    match diff.status() {
        DiffStatus::Passed => writeln!(
            out,
            "Result: {}. Nothing is weaker than the base.",
            paint.green("PASSED")
        ),
        DiffStatus::Weaker => {
            let them = if diff.changes().len() == 1 {
                "it"
            } else {
                "them"
            };
            writeln!(
                out,
                "Result: {}. {}. Undo {them} and fix the code, or ask a maintainer to \
                 approve {them}.",
                paint.red("WEAKER"),
                count(diff.changes().len(), "change", "changes")
            )
        }
        DiffStatus::Error => writeln!(
            out,
            "Result: {}. {}.",
            paint.red("ERROR"),
            count(diff.errors().len(), "error", "errors")
        ),
    }
}
