use std::io::{self, Write};

use serde::Serialize;

use super::config_errors::JsonConfigError;
use super::{SCHEMA_VERSION, write_document};
use crate::{Change, PolicyDiff};

/// Writes a policy diff as one JSON document (DES-0002 R-011).
/// Errors only if writing to `out` fails.
pub fn write_policy_diff(diff: &PolicyDiff, out: &mut impl Write) -> io::Result<()> {
    let document = JsonPolicyDiff {
        schema_version: SCHEMA_VERSION,
        status: diff.status().as_str(),
        changes: diff.changes().iter().map(JsonChange::new).collect(),
        notes: diff.notes(),
        errors: diff.errors().iter().map(JsonConfigError::new).collect(),
    };
    write_document(&document, out)
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct JsonPolicyDiff<'a> {
    schema_version: u32,
    status: &'static str,
    changes: Vec<JsonChange<'a>>,
    notes: &'a [String],
    errors: Vec<JsonConfigError<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct JsonChange<'a> {
    kind: &'static str,
    rule: &'static str,
    message: &'a str,
    location: JsonLocation,
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct JsonLocation {
    file: &'static str,
    line: Option<u32>,
    base: bool,
}

impl<'a> JsonChange<'a> {
    fn new(change: &'a Change) -> Self {
        Self {
            kind: change.kind.as_str(),
            rule: change.rule.as_str(),
            message: &change.message,
            location: JsonLocation {
                file: change.file(),
                line: change.line,
                base: change.base,
            },
        }
    }
}
