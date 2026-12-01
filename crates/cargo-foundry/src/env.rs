use std::ffi::OsString;
use std::io::{self, IsTerminal as _};
use std::path::PathBuf;

/// The parts of the process environment a run depends on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Env {
    /// The directory the command runs in, or `None` if it cannot be read;
    /// `check` without `--manifest-path` then finds no workspace.
    pub current_dir: Option<PathBuf>,
    /// The value of `$CARGO`, or `None` when it is unset (DES-0001 R-002).
    pub cargo: Option<OsString>,
    /// The value of `NO_COLOR`, or `None` when it is unset (DES-0001 R-026).
    pub no_color: Option<OsString>,
    /// Whether stdout is a terminal. Human output uses color only on a terminal.
    pub stdout_is_terminal: bool,
}

impl Env {
    /// The environment of the current process. A current directory that cannot be read
    /// is `None`, so `explain` and usage errors never depend on it.
    pub fn from_process() -> Self {
        Self {
            current_dir: std::env::current_dir().ok(),
            cargo: std::env::var_os("CARGO"),
            no_color: std::env::var_os("NO_COLOR"),
            stdout_is_terminal: io::stdout().is_terminal(),
        }
    }

    /// Whether human output may use color: only on a terminal with `NO_COLOR` unset,
    /// whatever its value (DES-0001 R-026).
    pub(crate) fn color(&self) -> bool {
        self.stdout_is_terminal && self.no_color.is_none()
    }
}
