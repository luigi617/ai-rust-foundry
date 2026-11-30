//! `cargo-foundry`: the `cargo foundry` command of AI-Native Rust Foundry.

mod cli;
mod explain;

use std::process::ExitCode;

use clap::Parser;

use cli::{Cargo, Command};

/// Exit code for usage errors and for results that are not a check outcome (DES-0001).
const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    // `parse` prints usage errors to stderr and exits 2 (R-002); `--help` and
    // `--version` print to stdout and exit 0.
    let Cargo::Foundry(foundry) = Cargo::parse();
    let name = match foundry.command {
        Command::Explain(args) => return explain::run(&args),
        Command::Check(_) => "check",
        Command::Init(_) => "init",
    };
    eprintln!("error: `cargo foundry {name}` is not implemented yet");
    ExitCode::from(EXIT_USAGE)
}
