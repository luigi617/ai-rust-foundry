mod files;
mod scan;
#[cfg(test)]
mod tests;

use std::fs;
use std::num::NonZeroU32;

use crate::rule::{
    CheckContext, Explanation, Level, Location, Param, ParamValue, Problem, Rule, RuleError,
    RuleId, RuleOutcome,
};
use files::{cannot_read, rust_files};
use scan::{Comment, code_comments};

/// The comment rules of DES-0003.
pub(crate) fn rules() -> Vec<Box<dyn Rule>> {
    vec![Box::new(MaxLines), Box::new(FileHeader)]
}

/// The default of `limit` (DES-0003 R-006).
const DEFAULT_LIMIT: i64 = 3;

static MAX_LINES_PARAMS: [Param; 1] = [Param {
    name: "limit",
    default: ParamValue::Integer(DEFAULT_LIMIT),
}];

static MAX_LINES: Explanation = Explanation {
    purpose: "Reports each code comment longer than `limit` lines. Long comments are slow \
              to read and go out of date, because no compiler checks them. Comments that \
              each start on their own line, on consecutive lines, count as one comment. \
              Doc comments (`///`, `//!`, `/** */`, `/*! */`) are not limited.",
    fix: "Say it in fewer lines, or let the code say it: a clearer name or a smaller \
          function.",
    limits: "Checks only the size of code comments, not what they say. A blank line splits \
             a comment in two. Checks every `.rs` file under the root except in `target/` \
             at the root and in folders whose name starts with `.`.",
    example: "[rules]\n\"comments.max-lines\" = { level = \"deny\", limit = 3 }",
};

static FILE_HEADER: Explanation = Explanation {
    purpose: "Reports each code comment at the top of a file, before the first token that \
              is not a comment. A file that needs an introduction gets a `//!` doc \
              comment, which rustdoc publishes.",
    fix: "Remove the comment. If it documents the module, make it a `//!` doc comment.",
    limits: "Checks only where a code comment is, not what it says, so every code comment \
             at the top is reported, license headers too. Checks every `.rs` file under \
             the root except in `target/` at the root and in folders whose name starts \
             with `.`.",
    example: "[rules]\n\"comments.file-header\" = \"warn\"",
};

/// `comments.max-lines` (DES-0003 R-005, R-006).
struct MaxLines;

impl Rule for MaxLines {
    fn id(&self) -> RuleId {
        RuleId::new("comments.max-lines")
    }

    fn default_level(&self) -> Level {
        Level::Deny
    }

    fn params(&self) -> &[Param] {
        &MAX_LINES_PARAMS
    }

    fn explanation(&self) -> &Explanation {
        &MAX_LINES
    }

    fn run(&self, ctx: &CheckContext<'_>) -> Result<RuleOutcome, RuleError> {
        let limit = ctx
            .params()
            .get("limit")
            .and_then(ParamValue::as_integer)
            .unwrap_or(DEFAULT_LIMIT);
        if limit < 1 {
            return Err(RuleError {
                reason: format!("`limit` is {limit}, so no comment can pass"),
                help: Some("Set `limit` to 1 or more.".to_owned()),
            });
        }
        check_files(ctx, |comment| {
            (i64::from(comment.lines) > limit).then(|| {
                (
                    format!("comment has {} lines; the limit is {limit}", comment.lines),
                    format!(
                        "Say it in {limit} lines or fewer, or let the code say it: a clearer \
                         name or a smaller function."
                    ),
                )
            })
        })
    }
}

/// `comments.file-header` (DES-0003 R-007).
struct FileHeader;

impl Rule for FileHeader {
    fn id(&self) -> RuleId {
        RuleId::new("comments.file-header")
    }

    fn default_level(&self) -> Level {
        Level::Deny
    }

    fn explanation(&self) -> &Explanation {
        &FILE_HEADER
    }

    fn run(&self, ctx: &CheckContext<'_>) -> Result<RuleOutcome, RuleError> {
        check_files(ctx, |comment| {
            comment.at_top.then(|| {
                (
                    "comment at the top of the file".to_owned(),
                    "Remove it. If it documents the module, make it a `//!` doc comment."
                        .to_owned(),
                )
            })
        })
    }
}

/// Runs `find` on each code comment of each `.rs` file. A comment for which it returns a
/// message and help is a problem at the file and the comment's first line.
fn check_files(
    ctx: &CheckContext<'_>,
    find: impl Fn(&Comment) -> Option<(String, String)>,
) -> Result<RuleOutcome, RuleError> {
    let mut problems = Vec::new();
    for file in rust_files(ctx.root())? {
        let bytes = fs::read(&file.path).map_err(|error| cannot_read(&file.relative, &error))?;
        let Ok(source) = String::from_utf8(bytes) else {
            // DES-0003 R-008: one problem at the file, so an exception can cover it.
            problems.push(problem(
                "file is not valid UTF-8".to_owned(),
                "Save the file as UTF-8, or add an exception for it.".to_owned(),
                &file.relative,
                None,
            ));
            continue;
        };
        for comment in code_comments(&source) {
            if let Some((message, help)) = find(&comment) {
                let line = NonZeroU32::new(comment.line);
                problems.push(problem(message, help, &file.relative, line));
            }
        }
    }
    Ok(RuleOutcome {
        problems,
        notes: Vec::new(),
    })
}

fn problem(message: String, help: String, file: &str, line: Option<NonZeroU32>) -> Problem {
    Problem {
        message,
        location: Some(Location {
            file: file.to_owned(),
            line,
        }),
        help: Some(help),
        output: None,
    }
}
