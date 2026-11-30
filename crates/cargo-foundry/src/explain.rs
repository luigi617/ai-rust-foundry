//! `cargo foundry explain <RULE-ID>` (DES-0001 R-012, R-013, R-014).

use std::io::{self, Write as _};
use std::process::ExitCode;

use foundry_core::registry;

use crate::EXIT_USAGE;
use crate::cli::ExplainArgs;

/// Prints the documentation of one rule to stdout. An unknown rule ID is an error that
/// lists every known ID and exits 2.
pub fn run(args: &ExplainArgs) -> ExitCode {
    let Some(rule) = registry::find(&args.rule_id) else {
        let known: Vec<&str> = registry::ids().map(|id| id.as_str()).collect();
        eprintln!("error: unknown rule ID `{}`", args.rule_id);
        eprintln!("help: known rule IDs: {}", known.join(", "));
        return ExitCode::from(EXIT_USAGE);
    };
    match io::stdout()
        .lock()
        .write_all(foundry_core::explain(rule).as_bytes())
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: could not write the explanation: {err}");
            ExitCode::from(EXIT_USAGE)
        }
    }
}
