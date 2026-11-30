//! Running one tool command and capturing its output (DES-0003 3.2.2, 3.2.4, 3.2.5).
//!
//! The tool rules run commands through [`ProcessRunner`], so tests can replace the
//! operating system with failures that are hard to cause for real (DES-0003 T-023).

use std::ffi::OsStr;
use std::io::{self, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;

/// A command to run, with stdin connected to nothing and the output captured.
#[derive(Debug, Clone, Copy)]
pub(super) struct ToolCommand<'a> {
    /// The cargo program.
    pub(super) program: &'a OsStr,
    /// The arguments, passed exactly as given.
    pub(super) args: &'a [&'a str],
    /// The working directory.
    pub(super) dir: &'a Path,
    /// Variables set on top of the inherited environment.
    pub(super) env: &'a [(&'a str, &'a str)],
}

/// How a command that ran to the end finished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ProcessOutput {
    /// The exit code, or `None` when the process was terminated by a signal.
    pub(super) code: Option<i32>,
    /// Everything the command wrote to stdout.
    pub(super) stdout: Vec<u8>,
    /// Everything the command wrote to stderr.
    pub(super) stderr: Vec<u8>,
}

/// Why a command gave no exit status.
#[derive(Debug)]
pub(super) enum ProcessError {
    /// The command could not be started.
    Start(io::Error),
    /// Its output could not be read.
    Read(io::Error),
    /// Waiting for it to end failed.
    Wait(io::Error),
}

/// Runs commands to the end.
pub(super) trait ProcessRunner {
    /// Runs `command`, reading stdout and stderr at the same time until both end.
    fn run(&self, command: &ToolCommand<'_>) -> Result<ProcessOutput, ProcessError>;
}

/// Runs commands as operating system processes.
pub(super) struct SystemRunner;

impl ProcessRunner for SystemRunner {
    fn run(&self, command: &ToolCommand<'_>) -> Result<ProcessOutput, ProcessError> {
        let mut child = Command::new(command.program)
            .args(command.args)
            .current_dir(command.dir)
            .envs(command.env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(ProcessError::Start)?;
        let read = read_both(&mut child);
        if read.is_err() {
            // Best effort: the result is already an error, and the child must not
            // outlive it.
            let _ = child.kill();
        }
        let status = child.wait();
        let (stdout, stderr) = read.map_err(ProcessError::Read)?;
        let status = status.map_err(ProcessError::Wait)?;
        Ok(ProcessOutput {
            code: status.code(),
            stdout,
            stderr,
        })
    }
}

/// Reads stdout and stderr to the end, each on its own thread, so that a full pipe
/// cannot block the child (DES-0003 R-019).
///
/// Each pipe is closed as soon as its reader returns. If one read fails, the child
/// then gets EPIPE on that stream and exits, so the other reader still reaches EOF
/// instead of hanging.
fn read_both(child: &mut Child) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(io::Error::other("the output pipes were not created"));
    };
    thread::scope(|scope| {
        let stderr = scope.spawn(move || read_all(stderr));
        let stdout = read_all(stdout);
        let stderr = stderr
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("the stderr reader panicked")));
        Ok((stdout?, stderr?))
    })
}

/// Reads `stream` to the end, consuming it so the pipe closes when reading stops.
fn read_all(mut stream: impl Read) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn sh(script: &str) -> Result<ProcessOutput, ProcessError> {
        let dir = std::env::temp_dir();
        SystemRunner.run(&ToolCommand {
            program: OsStr::new("sh"),
            args: &["-c", script],
            dir: &dir,
            env: &[("FOUNDRY_TEST_VALUE", "set")],
        })
    }

    #[test]
    fn captures_both_streams_and_the_exit_code() {
        let output = sh("printf out; printf \"$FOUNDRY_TEST_VALUE\" >&2; exit 3").expect("sh runs");
        assert_eq!(output.code, Some(3));
        assert_eq!(output.stdout, b"out");
        assert_eq!(output.stderr, b"set");
    }

    #[test]
    fn stdin_is_empty() {
        let output = sh("cat; echo done").expect("sh runs");
        assert_eq!(output.stdout, b"done\n");
    }

    #[test]
    fn a_signal_has_no_exit_code() {
        let output = sh("kill -9 $$").expect("sh runs");
        assert_eq!(output.code, None);
    }

    #[test]
    fn a_missing_program_cannot_start() {
        let dir = std::env::temp_dir();
        let result = SystemRunner.run(&ToolCommand {
            program: OsStr::new("/nonexistent/cargo"),
            args: &[],
            dir: &dir,
            env: &[],
        });
        assert!(matches!(result, Err(ProcessError::Start(_))), "{result:?}");
    }
}
