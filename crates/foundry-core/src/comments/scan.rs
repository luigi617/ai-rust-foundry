use ra_ap_rustc_lexer::{FrontmatterAllowed, TokenKind, strip_shebang, tokenize};

/// One code comment, counted as in DES-0003 section 3.2, "Counting lines".
pub(crate) struct Comment {
    /// The first line, counted from 1.
    pub(crate) line: u32,
    /// How many lines it covers.
    pub(crate) lines: u32,
    /// Whether it comes before the first token that is not a comment (DES-0003 R-007).
    pub(crate) at_top: bool,
}

/// The code comments of a Rust source file, in order. Comments are found with rustc's
/// lexer (DES-0003 R-002); doc comments are left out (R-003).
pub(crate) fn code_comments(source: &str) -> Vec<Comment> {
    // rustc ignores a leading byte order mark and a shebang line, so neither ends the top.
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let shebang = strip_shebang(source).unwrap_or(0);
    let mut comments: Vec<Comment> = Vec::new();
    let mut line = 1;
    let mut offset = shebang;
    let mut at_top = true;
    let mut code_line = None;
    let mut open = false;
    for token in tokenize(&source[shebang..], FrontmatterAllowed::Yes) {
        let start = line;
        let end = offset + token.len as usize;
        line += newlines(&source[offset..end]);
        offset = end;
        match token.kind {
            TokenKind::Whitespace => {}
            TokenKind::LineComment { doc_style: None }
            | TokenKind::BlockComment {
                doc_style: None, ..
            } => {
                // DES-0003 R-004: own-line comments on consecutive lines are one comment;
                // a comment after code on its line is its own comment.
                let own_line = code_line != Some(start);
                match comments.last_mut() {
                    Some(last) if open && own_line && start <= last.line + last.lines => {
                        last.lines = line - last.line + 1;
                    }
                    _ => comments.push(Comment {
                        line: start,
                        lines: line - start + 1,
                        at_top,
                    }),
                }
                open = own_line;
            }
            // Code, a doc comment or frontmatter ends both the top and the open comment.
            _ => {
                at_top = false;
                open = false;
                code_line = Some(line);
            }
        }
    }
    comments
}

/// How many line feeds `text` has.
fn newlines(text: &str) -> u32 {
    text.bytes().filter(|&byte| byte == b'\n').count() as u32
}
