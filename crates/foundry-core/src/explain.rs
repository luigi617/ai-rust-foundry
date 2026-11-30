//! The text printed by `cargo foundry explain <RULE-ID>` (DES-0001 R-012).

use crate::rule::Rule;

/// Renders a rule's documentation: its purpose, default level, parameters, exception
/// support, rule-specific topics, how to fix a violation, its limits and an example
/// config.
pub fn explain(rule: &dyn Rule) -> String {
    let doc = rule.doc();
    let mut out = format!("{}: {}\n", rule.id(), doc.summary);

    section(&mut out, "Purpose", doc.purpose);

    out.push('\n');
    out.push_str(&format!("Default level: {}\n", rule.default_level()));
    if rule.params().is_empty() {
        out.push_str("Parameters: none\n");
    } else {
        out.push_str("Parameters:\n");
        for param in rule.params() {
            let required = if param.required {
                "required unless the level is `allow`"
            } else {
                "optional"
            };
            out.push_str(&format!(
                "  {} ({}, {required})\n",
                param.name,
                param.ty.as_str()
            ));
            indented(&mut out, "    ", param.description);
        }
    }
    let exceptions = if rule.accepts_exceptions() {
        "accepted"
    } else {
        "not accepted; an `[[exceptions]]` entry for this rule is a config error"
    };
    out.push_str(&format!("Exceptions: {exceptions}\n"));

    for extra in doc.sections {
        section(&mut out, extra.title, extra.body);
    }
    section(&mut out, "How to fix", doc.fix);
    section(&mut out, "Limits", doc.limits);
    section(&mut out, "Example", doc.example);
    out
}

/// Appends a blank line, `title:` and the indented body.
fn section(out: &mut String, title: &str, body: &str) {
    out.push_str(&format!("\n{title}:\n"));
    indented(out, "  ", body);
}

/// Appends each line of `text` with `indent` in front. Leading and trailing newlines are
/// ignored, and blank lines stay empty.
fn indented(out: &mut String, indent: &str, text: &str) {
    for line in text.trim_matches('\n').lines() {
        if !line.is_empty() {
            out.push_str(indent);
            out.push_str(line);
        }
        out.push('\n');
    }
}

#[cfg(test)]
mod tests {
    use super::explain;
    use crate::registry;

    #[test]
    fn output_is_tidy() {
        for rule in registry::all() {
            let text = explain(*rule);
            for line in text.lines() {
                assert!(
                    line.chars().count() <= 100,
                    "{}: line too long: {line}",
                    rule.id()
                );
                assert_eq!(line, line.trim_end(), "{}: trailing space", rule.id());
            }
            assert!(
                text.ends_with('\n') && !text.ends_with("\n\n"),
                "{}",
                rule.id()
            );
        }
    }

    #[test]
    fn parameters_are_listed_with_type_and_requirement() {
        let rule = registry::find("integrity.policy-weakening").expect("known rule");
        let text = explain(rule);
        assert!(
            text.contains("Parameters:\n  base (string, required unless the level is `allow`)\n")
        );
    }
}
