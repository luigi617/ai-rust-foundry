use std::io::{self, Write};

use super::text::write_line;
use crate::rule::Rule;

/// Writes a rule's purpose, default level, parameters, fix, limits and example, without
/// color. Errors only if writing to `out` fails.
pub fn write_explanation(rule: &dyn Rule, out: &mut impl Write) -> io::Result<()> {
    let explanation = rule.explanation();
    writeln!(out, "{}", rule.id())?;
    write_section(out, "Purpose", explanation.purpose)?;
    writeln!(out)?;
    writeln!(out, "Default level: {}", rule.default_level())?;
    if rule.params().is_empty() {
        writeln!(out, "Parameters: none")?;
    } else {
        writeln!(out, "Parameters:")?;
        for param in rule.params() {
            writeln!(
                out,
                "  {} ({}, default {})",
                param.name,
                param.ty(),
                param.default
            )?;
        }
    }
    write_section(out, "How to fix", explanation.fix)?;
    write_section(out, "Limits", explanation.limits)?;
    write_section(out, "Example", explanation.example)
}

/// Writes a blank line, `title:` and the text indented below it. Leading and trailing
/// blank lines of the text are dropped.
fn write_section(out: &mut impl Write, title: &str, text: &str) -> io::Result<()> {
    writeln!(out)?;
    writeln!(out, "{title}:")?;
    for line in text.trim_matches('\n').lines() {
        write_line(out, "  ", line)?;
    }
    Ok(())
}
