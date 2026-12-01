use std::io;
use std::process::ExitCode;

use cargo_foundry::Env;
use foundry_core::{CheckOptions, Registry};

fn main() -> ExitCode {
    let code = cargo_foundry::run(
        std::env::args_os(),
        &Registry::builtin(),
        &CheckOptions::default(),
        &Env::from_process(),
        &mut io::stdout().lock(),
        &mut io::stderr().lock(),
    );
    ExitCode::from(code)
}
