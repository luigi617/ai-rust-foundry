//! The human and JSON reporters (DES-0001 section 3.2.4).
//!
//! Each reporter writes either a [`Report`](crate::Report) from the check engine or the
//! list of config errors that stopped a run. The output depends only on its input, so the
//! same report always gives the same bytes (DES-0001 R-055, R-056). The JSON format is the
//! stable interface for tools; the human format is meant for reading.

pub mod human;
pub mod json;

#[cfg(test)]
mod tests;

/// Whether human output may use terminal color: only when stdout is a terminal and
/// `NO_COLOR` is not set, whatever its value (DES-0001 R-057).
///
/// `no_color` is the value of the `NO_COLOR` environment variable, or `None` when it is
/// unset.
pub fn color_enabled(stdout_is_terminal: bool, no_color: Option<&std::ffi::OsStr>) -> bool {
    stdout_is_terminal && no_color.is_none()
}
