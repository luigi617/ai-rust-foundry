//! A test helper, not an example: the tests link or copy it in place of `cargo` or `git`.
//!
//! It reads a file next to itself with the same name and the `.txt` extension. Its
//! lines are the log file, the real tool, and the first argument to pass to the real
//! tool, or `*` for every call. Each call appends its arguments, joined by spaces, to the
//! log. A passed call runs the real tool and exits with its code; any other exits 0.

use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let exe = env::current_exe().expect("path of the fake tool");
    let config = fs::read_to_string(exe.with_extension("txt")).expect("read the fake's config");
    let [log, real, pass] = [0, 1, 2].map(|index| config.lines().nth(index).expect("3 lines"));
    let args: Vec<String> = env::args().skip(1).collect();
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .expect("open the log");
    writeln!(file, "{}", args.join(" ")).expect("write the log");
    if pass != "*" && args.first().map(String::as_str) != Some(pass) {
        return ExitCode::SUCCESS;
    }
    let status = Command::new(real)
        .args(&args)
        .status()
        .expect("run the real tool");
    ExitCode::from(
        status
            .code()
            .map_or(1, |code| u8::try_from(code).unwrap_or(1)),
    )
}
