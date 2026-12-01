use std::io::{self, Write};

use foundry_core::Registry;
use foundry_core::config::ConfigError;
use foundry_core::reporter::{human, json};

use crate::EXIT_USAGE;
use crate::cli::{ExplainArgs, Format};

/// Prints a rule's explanation with exit code 0. An unknown ID has exit code 2 and an
/// error that lists every known ID: on `stderr`, and as a `config-error` document in JSON.
pub fn run(
    args: &ExplainArgs,
    registry: &Registry,
    mut stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> io::Result<u8> {
    let Some(rule) = registry.find(&args.rule_id) else {
        let error = unknown_rule(&args.rule_id, registry);
        let help = error.help.as_deref().unwrap_or_default();
        let _ = writeln!(stderr, "error: {}\nhelp: {help}", error.message);
        if let Format::Json = args.format {
            json::write_config_errors(&[error], &mut stdout)?;
        }
        stdout.flush()?;
        return Ok(EXIT_USAGE);
    };
    match args.format {
        Format::Human => human::write_explanation(rule, &mut stdout)?,
        Format::Json => json::write_explanation(rule, &mut stdout)?,
    }
    stdout.flush()?;
    Ok(0)
}

/// The error for an unknown rule ID (DES-0001 R-007). It has no file, position or key.
fn unknown_rule(id: &str, registry: &Registry) -> ConfigError {
    ConfigError {
        file: None,
        line: None,
        column: None,
        key: None,
        message: format!("unknown rule ID `{id}`"),
        help: Some(registry.known_ids_help()),
    }
}
