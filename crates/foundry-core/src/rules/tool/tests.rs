//! Tests of the tool rules with a replaced process runner (DES-0003 section 5).

use std::cell::RefCell;
use std::io;

use super::*;

/// What a scripted call returns.
enum Reply {
    Exit(Option<i32>, &'static str, &'static str),
    Fail(fn(io::Error) -> ProcessError),
}

/// A runner that records each call's arguments and answers from a script.
struct Scripted {
    reply: fn(&[&str]) -> Reply,
    calls: RefCell<Vec<String>>,
}

impl Scripted {
    fn new(reply: fn(&[&str]) -> Reply) -> Self {
        Self {
            reply,
            calls: RefCell::new(Vec::new()),
        }
    }

    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

impl ProcessRunner for Scripted {
    fn run(&self, command: &ToolCommand<'_>) -> Result<ProcessOutput, ProcessError> {
        assert_eq!(command.program, "/ws/cargo");
        assert_eq!(command.dir, std::path::Path::new("/ws"));
        assert_eq!(command.env, [("CARGO_TERM_COLOR", "never")]);
        self.calls.borrow_mut().push(command.args.join(" "));
        match (self.reply)(command.args) {
            Reply::Exit(code, stdout, stderr) => Ok(ProcessOutput {
                code,
                stdout: stdout.into(),
                stderr: stderr.into(),
            }),
            Reply::Fail(stage) => Err(stage(io::Error::other("broken pipe"))),
        }
    }
}

fn ctx() -> CheckContext {
    CheckContext::new("/ws", "/ws/cargo")
}

fn passing(_: &[&str]) -> Reply {
    Reply::Exit(Some(0), "", "")
}

#[test]
fn exit_code_zero_passes_after_the_probe() {
    let runner = Scripted::new(passing);
    let outcome = CLIPPY.run_with(&ctx(), &runner).expect("completes");
    assert_eq!(outcome, RuleOutcome::default());
    assert_eq!(
        runner.calls(),
        [
            "clippy --version",
            "clippy --workspace --all-targets -- -D warnings"
        ]
    );

    let runner = Scripted::new(passing);
    FMT.run_with(&ctx(), &runner).expect("completes");
    assert_eq!(runner.calls(), ["fmt --version", "fmt --all -- --check"]);

    let runner = Scripted::new(passing);
    TEST.run_with(&ctx(), &runner).expect("completes");
    assert_eq!(runner.calls(), ["test --workspace"]);
}

// DES-0003 R-009, R-016, R-017
#[test]
fn a_non_zero_exit_code_is_one_finding_with_the_tail() {
    let runner = Scripted::new(|_| Reply::Exit(Some(101), "test a ... FAILED\n", "error\n"));
    let outcome = TEST.run_with(&ctx(), &runner).expect("completes");
    assert_eq!(
        outcome.findings,
        [Finding {
            message: "`cargo test --workspace` exited with code 101".to_owned(),
            location: None,
            help: Some(
                "Fix the failing tests or build errors shown above. Run \
                 `cargo test --workspace` to see the full output."
                    .to_owned()
            ),
            output: Some("stdout:\ntest a ... FAILED\n\nstderr:\nerror".to_owned()),
        }]
    );
}

#[test]
fn a_failure_without_output_has_no_output() {
    let runner = Scripted::new(|args| match args {
        ["fmt", "--version"] => Reply::Exit(Some(0), "", ""),
        _ => Reply::Exit(Some(1), "", ""),
    });
    let outcome = FMT.run_with(&ctx(), &runner).expect("completes");
    assert_eq!(outcome.findings.len(), 1);
    assert_eq!(outcome.findings[0].output, None);
    assert_eq!(
        outcome.findings[0].help.as_deref(),
        Some("Run `cargo fmt --all` to format the code, then run `cargo foundry check` again.")
    );
}

// DES-0003 R-011 to R-013
#[test]
fn a_failed_probe_is_an_error_and_skips_the_command() {
    let runner = Scripted::new(|_| Reply::Exit(Some(1), "", "no rustfmt"));
    let err = FMT.run_with(&ctx(), &runner).expect_err("probe fails");
    assert_eq!(err.reason, "`cargo fmt --version` exited with code 1");
    assert_eq!(
        err.help.as_deref(),
        Some(
            "rustfmt is not installed for this toolchain. Install it with \
             `rustup component add rustfmt`."
        )
    );
    assert_eq!(runner.calls(), ["fmt --version"]);

    let runner = Scripted::new(|_| Reply::Fail(ProcessError::Start));
    let err = CLIPPY.run_with(&ctx(), &runner).expect_err("probe fails");
    assert!(err.reason.starts_with("could not start `/ws/cargo`: "));
    assert!(
        err.help
            .is_some_and(|help| help.contains("`rustup component add clippy`"))
    );
    assert_eq!(runner.calls(), ["clippy --version"]);
}

// DES-0003 R-014
#[test]
fn a_signal_is_an_error() {
    let runner = Scripted::new(|_| Reply::Exit(None, "", ""));
    let err = TEST.run_with(&ctx(), &runner).expect_err("killed");
    assert_eq!(
        err.reason,
        "`cargo test --workspace` was terminated by a signal"
    );
}

// DES-0003 T-023
#[test]
fn read_and_wait_failures_are_errors() {
    let runner = Scripted::new(|_| Reply::Fail(ProcessError::Read));
    let err = TEST.run_with(&ctx(), &runner).expect_err("no answer");
    assert_eq!(
        err.reason,
        "could not read the output of `cargo test --workspace`: broken pipe"
    );

    let runner = Scripted::new(|_| Reply::Fail(ProcessError::Wait));
    let err = TEST.run_with(&ctx(), &runner).expect_err("no answer");
    assert_eq!(
        err.reason,
        "could not wait for `cargo test --workspace` to end: broken pipe"
    );
}

// DES-0003 R-028
#[test]
fn reports_progress_before_the_command() {
    thread_local! {
        static LINES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }
    let ctx =
        ctx().with_progress(|line| LINES.with(|lines| lines.borrow_mut().push(line.to_owned())));
    TEST.run_with(&ctx, &Scripted::new(passing))
        .expect("completes");
    CLIPPY
        .run_with(&ctx, &Scripted::new(passing))
        .expect("completes");
    let lines = LINES.with(|lines| lines.borrow().clone());
    assert_eq!(
        lines,
        [
            "Running tool.test: cargo test --workspace",
            "Running tool.clippy: cargo clippy --workspace --all-targets -- -D warnings",
        ]
    );
}
