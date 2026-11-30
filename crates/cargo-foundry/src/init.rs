//! `cargo foundry init` (DES-0001 section 3.2.1, R-008 to R-011).
//!
//! Finds the workspace root like `check` and creates `<root>/foundry.toml` from
//! [`INIT_TEMPLATE`] with an exclusive create, so an existing file (or a symlink at that
//! path) is never opened for writing. It does not run git (DES-0004 R-028).

use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::Path;
use std::process::ExitCode;

use foundry_core::config::{CONFIG_FILE, INIT_TEMPLATE};

use crate::EXIT_USAGE;
use crate::cli::InitArgs;
use crate::workspace;

/// Creates the policy file and exits 0, or prints why it could not and exits 2.
pub fn run(args: &InitArgs) -> ExitCode {
    let cargo = workspace::cargo_program();
    let root = match workspace::locate_root(&cargo, args.manifest_path.as_deref()) {
        Ok(root) => root,
        Err(reason) => {
            eprintln!("error: no Cargo workspace found: {reason}");
            eprintln!(
                "help: run `cargo foundry init` inside a Cargo workspace, or pass `--manifest-path`"
            );
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let path = root.join(CONFIG_FILE);
    match create(&path) {
        Ok(()) => {
            eprintln!("Created `{}`", path.display());
            ExitCode::SUCCESS
        }
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
            eprintln!(
                "error: `{}` already exists; it was not changed",
                path.display()
            );
            ExitCode::from(EXIT_USAGE)
        }
        Err(err) => {
            eprintln!("error: could not create `{}`: {err}", path.display());
            ExitCode::from(EXIT_USAGE)
        }
    }
}

/// Writes the template to a new file at `path`. A file that this call created but could
/// not fill is removed again, so a failed run leaves nothing behind.
fn create(path: &Path) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(INIT_TEMPLATE.as_bytes())
        .and_then(|()| file.sync_all())
        .inspect_err(|_| {
            // Best effort: the write error is the one worth reporting.
            let _ = fs::remove_file(path);
        })
}
