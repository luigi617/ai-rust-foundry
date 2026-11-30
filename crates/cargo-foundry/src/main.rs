//! `cargo-foundry`: the `cargo foundry` command of AI-Native Rust Foundry.

mod check;
mod cli;
mod explain;
mod workspace;

use std::process::ExitCode;

use clap::Parser;

use cli::{Cargo, Command};

/// Exit code for usage errors and for results that are not a check outcome (DES-0001).
const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    // `parse` prints usage errors to stderr and exits 2 (R-002); `--help` and
    // `--version` print to stdout and exit 0.
    let Cargo::Foundry(foundry) = Cargo::parse();
    match foundry.command {
        Command::Check(args) => check::run(&args),
        Command::Explain(args) => explain::run(&args),
        Command::Init(_) => {
            eprintln!("error: `cargo foundry init` is not implemented yet");
            ExitCode::from(EXIT_USAGE)
        }
    }
}
