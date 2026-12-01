use std::io::{self, Write};

/// Writes `text` after `first`, putting further lines after `indent`,
/// so no line ends in spaces.
pub(super) fn write_text(
    out: &mut impl Write,
    first: &str,
    indent: &str,
    text: &str,
) -> io::Result<()> {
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
pub(super) fn write_line(out: &mut impl Write, indent: &str, line: &str) -> io::Result<()> {
    if line.is_empty() {
        writeln!(out)
    } else {
        writeln!(out, "{indent}{line}")
    }
}

pub(super) fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Wraps text in ANSI color codes when color is enabled.
#[derive(Clone, Copy)]
pub(super) struct Paint(pub(super) bool);

impl Paint {
    pub(super) fn red(self, text: &str) -> String {
        self.paint("31", text)
    }

    pub(super) fn green(self, text: &str) -> String {
        self.paint("32", text)
    }

    pub(super) fn yellow(self, text: &str) -> String {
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
