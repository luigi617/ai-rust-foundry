//! Reading declared dependencies from `cargo metadata --format-version 1 --no-deps`
//! (DES-0002 R-019 to R-024).

use std::fmt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde::Deserialize;

use crate::rule::{CheckContext, RuleError};

/// The arguments of the metadata command, before any `--manifest-path`.
const ARGS: [&str; 4] = ["metadata", "--format-version", "1", "--no-deps"];

/// How many lines of Cargo's stderr an error reason keeps (DES-0002 R-023).
const STDERR_TAIL_LINES: usize = 20;

/// The parts of the `cargo metadata` output that the rule uses.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct Metadata {
    pub(super) packages: Vec<Package>,
    pub(super) workspace_members: Vec<String>,
    pub(super) workspace_root: PathBuf,
}

/// A package in the `cargo metadata` output.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct Package {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) manifest_path: PathBuf,
    pub(super) dependencies: Vec<Dependency>,
}

/// One dependency declaration of a package.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct Dependency {
    /// The real package name.
    pub(super) name: String,
    /// The key used in `Cargo.toml`, when it differs from the package name.
    pub(super) rename: Option<String>,
    /// `null` for a normal dependency.
    pub(super) kind: Option<Kind>,
    pub(super) optional: bool,
    /// The `cfg(...)` expression or target triple of a target-specific declaration.
    pub(super) target: Option<String>,
}

impl Dependency {
    /// The dependency's kind, with `null` read as normal.
    pub(super) fn kind(&self) -> Kind {
        self.kind.unwrap_or(Kind::Normal)
    }

    /// The key the declaration uses in `Cargo.toml`.
    pub(super) fn key(&self) -> &str {
        self.rename.as_deref().unwrap_or(&self.name)
    }
}

/// A dependency kind, ordered as diagnostics are sorted: normal, build, dev.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Kind {
    Normal,
    Build,
    Dev,
}

impl Kind {
    /// The kind's name in diagnostic messages.
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Build => "build",
            Self::Dev => "dev",
        }
    }

    /// The name of the manifest table that holds dependencies of this kind.
    pub(super) const fn table(self) -> &'static str {
        match self {
            Self::Normal => "dependencies",
            Self::Build => "build-dependencies",
            Self::Dev => "dev-dependencies",
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Runs `<cargo> metadata --format-version 1 --no-deps [--manifest-path PATH]` in the
/// workspace root and parses its output.
///
/// # Errors
///
/// Returns a rule error when Cargo cannot be started, exits non-zero, or prints output
/// that cannot be parsed.
pub(super) fn load(ctx: &CheckContext) -> Result<Metadata, RuleError> {
    let program = ctx.cargo().to_string_lossy();
    let mut command = Command::new(ctx.cargo());
    command
        .args(ARGS)
        .current_dir(ctx.root())
        .env("CARGO_TERM_COLOR", "never")
        .stdin(Stdio::null());
    if let Some(path) = ctx.manifest_path() {
        command.arg("--manifest-path").arg(path);
    }
    let output = command.output().map_err(|err| RuleError {
        reason: format!("could not run `{program}`: {err}"),
        help: None,
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let mut reason = format!("`{program} metadata` failed ({})", output.status);
        let tail = tail(&stderr, STDERR_TAIL_LINES);
        if !tail.is_empty() {
            reason.push_str(":\n");
            reason.push_str(tail);
        }
        return Err(RuleError {
            reason,
            help: Some(format!(
                "Fix the problem Cargo reports, then check it with `{program} {}`.",
                ARGS.join(" ")
            )),
        });
    }
    parse(&output.stdout).map_err(|err| RuleError {
        reason: format!("could not parse the output of `{program} metadata`: {err}"),
        help: None,
    })
}

/// Parses the JSON printed by `cargo metadata --format-version 1`.
pub(super) fn parse(json: &[u8]) -> serde_json::Result<Metadata> {
    serde_json::from_slice(json)
}

/// The last `lines` lines of `text`, without trailing blank lines.
fn tail(text: &str, lines: usize) -> &str {
    let text = text.trim_end();
    let start = text
        .rmatch_indices('\n')
        .nth(lines.saturating_sub(1))
        .map_or(0, |(index, _)| index + 1);
    &text[start..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_keeps_the_last_lines() {
        assert_eq!(tail("a\nb\nc\n\n", 2), "b\nc");
        assert_eq!(tail("a\nb\n", 5), "a\nb");
        assert_eq!(tail("", 20), "");
        let long: String = (1..=30).map(|n| format!("line {n}\n")).collect();
        let kept = tail(&long, STDERR_TAIL_LINES);
        assert!(
            kept.starts_with("line 11\n") && kept.ends_with("line 30"),
            "{kept}"
        );
    }

    #[test]
    fn parses_dependency_kinds() {
        let metadata = parse(
            br#"{"packages":[{"id":"a 0.1.0","name":"a","manifest_path":"/w/a/Cargo.toml",
            "dependencies":[
              {"name":"b","rename":null,"kind":null,"optional":false,"target":null},
              {"name":"c","rename":"see","kind":"build","optional":true,"target":"cfg(unix)"},
              {"name":"d","kind":"dev","optional":false,"target":null,"extra":1}]}],
            "workspace_members":["a 0.1.0"],"workspace_root":"/w","version":1}"#,
        )
        .expect("valid metadata");
        let kinds: Vec<Kind> = metadata.packages[0]
            .dependencies
            .iter()
            .map(Dependency::kind)
            .collect();
        assert_eq!(kinds, [Kind::Normal, Kind::Build, Kind::Dev]);
        assert_eq!(metadata.packages[0].dependencies[1].key(), "see");
        assert_eq!(metadata.packages[0].dependencies[0].key(), "b");
    }

    // DES-0002 T-022 at unit level.
    #[test]
    fn rejects_output_that_is_not_metadata() {
        assert!(parse(b"{not json").is_err());
        assert!(parse(b"{}").is_err());
    }
}
