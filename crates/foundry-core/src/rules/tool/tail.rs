//! The output tail of a failed tool command (DES-0003 3.2.5, R-018).

/// The most lines kept from one stream, not counting marker lines.
const MAX_LINES: usize = 40;
/// The most bytes kept from one stream, not counting marker lines.
const MAX_BYTES: usize = 4096;

/// The diagnostic `output` for a command's captured streams: a `stdout:` block, a blank
/// line and a `stderr:` block. A stream that is empty after cleaning has no block, and
/// with no blocks there is no output.
pub(super) fn output(stdout: &[u8], stderr: &[u8]) -> Option<String> {
    let blocks: Vec<String> = [("stdout:", stdout), ("stderr:", stderr)]
        .into_iter()
        .filter_map(|(header, bytes)| {
            let lines = tail(bytes)?;
            Some(
                std::iter::once(header.to_owned())
                    .chain(lines)
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        })
        .collect();
    (!blocks.is_empty()).then(|| blocks.join("\n\n"))
}

/// The last part of one stream, as lines with the marker lines in front. `None` when
/// the stream is empty after removing escape sequences and control characters.
pub(super) fn tail(bytes: &[u8]) -> Option<Vec<String>> {
    // Steps 1 to 3.
    let text = clean(&strip_escapes(&String::from_utf8_lossy(bytes)));
    if text.is_empty() {
        return None;
    }
    // Step 4.
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    // Steps 5 and 6.
    let mut dropped = lines.len().saturating_sub(MAX_LINES);
    while lines.len() - dropped > 1 && joined_len(&lines[dropped..]) > MAX_BYTES {
        dropped += 1;
    }
    let kept = &lines[dropped..];
    // Steps 7 and 8.
    let mut tail = Vec::with_capacity(kept.len() + 2);
    if dropped > 0 {
        tail.push(format!("[... {dropped} earlier lines omitted ...]"));
    }
    match kept {
        [line] if line.len() > MAX_BYTES => {
            tail.push(format!(
                "[... line truncated to last {MAX_BYTES} bytes ...]"
            ));
            tail.push(suffix(line).to_owned());
        }
        _ => tail.extend(kept.iter().map(|line| (*line).to_owned())),
    }
    Some(tail)
}

/// The length of `lines` joined with `\n`.
fn joined_len(lines: &[&str]) -> usize {
    lines.iter().map(|line| line.len()).sum::<usize>() + lines.len().saturating_sub(1)
}

/// The longest suffix of `line` of at most [`MAX_BYTES`] bytes that starts at a
/// character boundary.
fn suffix(line: &str) -> &str {
    let mut start = line.len().saturating_sub(MAX_BYTES);
    while !line.is_char_boundary(start) {
        start += 1;
    }
    &line[start..]
}

/// Removes CSI and OSC sequences, and any other `ESC` with the character after it.
fn strip_escapes(text: &str) -> String {
    const ESC: char = '\x1b';
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != ESC {
            out.push(c);
            continue;
        }
        match chars.next() {
            // CSI: parameter and intermediate bytes, up to and including a final byte.
            Some('[') => {
                for c in chars.by_ref() {
                    if ('\x40'..='\x7e').contains(&c) {
                        break;
                    }
                }
            }
            // OSC: up to and including `BEL` or `ESC \`.
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\x07' {
                        break;
                    }
                    if c == ESC && chars.clone().next() == Some('\\') {
                        chars.next();
                        break;
                    }
                }
            }
            // Any other escape is two characters; a lone `ESC` at the end is dropped.
            _ => {}
        }
    }
    out
}

/// Turns `\r\n` and lone `\r` into `\n`, and removes every other control character
/// except `\n` and `\t`.
fn clean(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .map(|c| if c == '\r' { '\n' } else { c })
        .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The content lines of a tail, without markers.
    fn content(tail: &[String]) -> Vec<&str> {
        tail.iter()
            .map(String::as_str)
            .filter(|line| !line.starts_with("[... "))
            .collect()
    }

    /// Every tail keeps at most 40 lines and 4096 bytes of content.
    fn assert_limits(tail: &[String]) {
        let lines = content(tail);
        assert!(lines.len() <= MAX_LINES, "{} lines", lines.len());
        assert!(
            joined_len(&lines) <= MAX_BYTES,
            "{} bytes",
            joined_len(&lines)
        );
    }

    fn tail_of(text: &str) -> Vec<String> {
        let tail = tail(text.as_bytes()).expect("non-empty tail");
        assert_limits(&tail);
        tail
    }

    // DES-0003 T-014 (a)
    #[test]
    fn keeps_the_last_40_of_many_short_lines() {
        let text: String = (1..=10_000).map(|i| format!("line {i}\n")).collect();
        let tail = tail_of(&text);
        assert_eq!(tail[0], "[... 9960 earlier lines omitted ...]");
        let expected: Vec<String> = (9961..=10_000).map(|i| format!("line {i}")).collect();
        assert_eq!(tail[1..], expected[..]);
    }

    // DES-0003 T-014 (b)
    #[test]
    fn removes_escape_sequences_and_keeps_the_text() {
        let text = "\x1b[1;31merror\x1b[0m: \x1b]8;;https://example.com\x1b\\link\x1b]8;;\x1b\\ \
                    \x1b]0;title\x07done \x1bxok\x1b";
        assert_eq!(tail_of(text), ["error: link done ok"]);
    }

    // DES-0003 T-014 (c)
    #[test]
    fn replaces_invalid_utf8() {
        let tail = tail(b"bad \xff\xfe bytes").expect("non-empty tail");
        assert_eq!(tail, ["bad \u{FFFD}\u{FFFD} bytes"]);
    }

    // DES-0003 T-014 (d)
    #[test]
    fn truncates_one_long_line_at_a_character_boundary() {
        // 3-byte characters, so 4096 bytes from the end is not a boundary.
        let line = "é".repeat(10) + &"€".repeat(3400);
        let tail = tail_of(&line);
        assert_eq!(tail[0], "[... line truncated to last 4096 bytes ...]");
        assert_eq!(tail.len(), 2);
        assert!(tail[1].len() <= MAX_BYTES && tail[1].len() > MAX_BYTES - 3);
        assert!(line.ends_with(&tail[1]));
    }

    // DES-0003 T-014 (e)
    #[test]
    fn carriage_returns_become_line_breaks() {
        let tail = tail_of("Compiling 1/3\rCompiling 2/3\rdone\r\nnext\x08\n");
        assert_eq!(tail, ["Compiling 1/3", "Compiling 2/3", "done", "next"]);
    }

    // DES-0003 T-014 (f)
    #[test]
    fn a_final_newline_does_not_add_a_line() {
        assert_eq!(tail_of("a\nb\n"), ["a", "b"]);
    }

    // DES-0003 T-014 (g)
    #[test]
    fn drops_lines_until_the_rest_fits_in_4096_bytes() {
        let text: String = (0..30).map(|i| format!("{i:0>200}\n")).collect();
        let tail = tail_of(&text);
        // 20 lines of 200 bytes and 19 separators fit in 4096 bytes; 21 lines do not.
        assert_eq!(tail[0], "[... 10 earlier lines omitted ...]");
        assert_eq!(tail.len(), 21);
        assert!(tail[1].ends_with("10"));
    }

    #[test]
    fn many_long_lines_drop_to_one_truncated_line() {
        let text: String = (0..50)
            .map(|i| format!("{i}{}\n", "x".repeat(5000)))
            .collect();
        let tail = tail_of(&text);
        assert_eq!(tail[0], "[... 49 earlier lines omitted ...]");
        assert_eq!(tail[1], "[... line truncated to last 4096 bytes ...]");
        assert_eq!(tail[2], "x".repeat(MAX_BYTES));
    }

    #[test]
    fn a_stream_that_is_empty_after_cleaning_has_no_block() {
        assert_eq!(tail(b""), None);
        assert_eq!(tail(b"\x1b[0m\x07"), None);
        assert_eq!(output(b"", b"\x1b[0m"), None);
    }

    #[test]
    fn blocks_are_separated_by_a_blank_line() {
        assert_eq!(output(b"out\n", b""), Some("stdout:\nout".to_owned()));
        assert_eq!(output(b"", b"err\n"), Some("stderr:\nerr".to_owned()));
        assert_eq!(
            output(b"o1\no2\n", b"e1\n"),
            Some("stdout:\no1\no2\n\nstderr:\ne1".to_owned())
        );
    }
}
