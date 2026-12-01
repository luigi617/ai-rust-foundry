use std::io::{self, Write};

use serde::Serialize;

use super::{SCHEMA_VERSION, write_document};
use crate::rule::{ParamValue, Rule};

/// Writes a rule's explanation as one JSON document (DES-0001 R-007).
/// Errors only if writing to `out` fails.
pub fn write_explanation(rule: &dyn Rule, out: &mut impl Write) -> io::Result<()> {
    let explanation = rule.explanation();
    let document = JsonExplanation {
        schema_version: SCHEMA_VERSION,
        rule: rule.id().as_str(),
        default_level: rule.default_level().as_str(),
        parameters: rule
            .params()
            .iter()
            .map(|param| JsonParam {
                name: param.name,
                ty: param.ty().as_str(),
                default: json_value(&param.default),
            })
            .collect(),
        purpose: explanation.purpose,
        fix: explanation.fix,
        limits: explanation.limits,
        example: explanation.example,
    };
    write_document(&document, out)
}

fn json_value(value: &ParamValue) -> serde_json::Value {
    match value {
        ParamValue::String(text) => text.as_ref().into(),
        ParamValue::Integer(number) => (*number).into(),
        ParamValue::Boolean(flag) => (*flag).into(),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct JsonExplanation<'a> {
    schema_version: u32,
    rule: &'static str,
    default_level: &'static str,
    parameters: Vec<JsonParam>,
    purpose: &'a str,
    fix: &'a str,
    limits: &'a str,
    example: &'a str,
}

#[derive(Serialize)]
struct JsonParam {
    name: &'static str,
    #[serde(rename = "type")]
    ty: &'static str,
    default: serde_json::Value,
}
