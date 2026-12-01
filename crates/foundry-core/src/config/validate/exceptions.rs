use super::Validator;
use crate::config::error::KeyPath;
use crate::config::exception::{self, Exception};
use crate::config::tree::Node;

const EXCEPTION_KEYS: [&str; 3] = ["rule", "path", "reason"];

impl Validator<'_, '_> {
    pub(super) fn exceptions(&mut self, node: &Node, path: &KeyPath) -> Vec<Exception> {
        let mut exceptions = Vec::new();
        for (index, pos, fields) in self.array_of_tables(node, path) {
            let path = path.index(index);
            let [rule, glob, reason] =
                self.fields(fields, &path, "keys in an exception", EXCEPTION_KEYS);

            let rule = self
                .required(rule, pos, &path, "rule")
                .and_then(|entry| Some((entry, self.string(entry, &path)?)))
                .and_then(|(entry, text)| {
                    let rule = self.registry.find(text).map(|rule| rule.id());
                    if rule.is_none() {
                        self.unknown_rule(text, entry.value.pos, &path.key("rule"), None);
                    }
                    rule
                });

            let glob = self
                .required(glob, pos, &path, "path")
                .and_then(|entry| Some((entry, self.string(entry, &path)?)))
                .and_then(|(entry, text)| match exception::compile(text) {
                    Ok(matcher) => Some((text.to_owned(), matcher)),
                    Err(message) => {
                        let help = "write a glob relative to the workspace root, for example \
                                    `crates/legacy/**`";
                        self.error(
                            entry.value.pos,
                            Some(&path.key("path")),
                            message,
                            Some(help.to_owned()),
                        );
                        None
                    }
                });

            let reason = self
                .required(reason, pos, &path, "reason")
                .and_then(|entry| Some((entry, self.string(entry, &path)?)))
                .and_then(|(entry, text)| {
                    if text.trim().is_empty() {
                        self.error(
                            entry.value.pos,
                            Some(&path.key("reason")),
                            "`reason` must not be blank",
                            Some(
                                "say why the exception is needed, for example with a tracking \
                                 issue"
                                    .to_owned(),
                            ),
                        );
                        None
                    } else {
                        Some(text.to_owned())
                    }
                });

            if let (Some(rule), Some((path, matcher)), Some(reason)) = (rule, glob, reason) {
                exceptions.push(Exception {
                    rule,
                    path,
                    reason,
                    matcher,
                });
            }
        }
        exceptions
    }

    /// Reports an unknown rule ID. `dotted` is the known ID an unquoted dotted key was
    /// meant to be, if any.
    pub(super) fn unknown_rule(
        &mut self,
        id: &str,
        pos: Option<usize>,
        path: &KeyPath,
        dotted: Option<String>,
    ) {
        let known = self.registry.known_ids_help();
        let help = match dotted {
            Some(dotted) => format!(
                "write `\"{dotted}\" = ...` with quotes; an unquoted dotted key creates a \
                 nested table; {known}"
            ),
            None => known,
        };
        self.error(
            pos,
            Some(path),
            format!("unknown rule ID `{id}`"),
            Some(help),
        );
    }
}
