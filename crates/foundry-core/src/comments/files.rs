use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::rule::RuleError;

/// A `.rs` file to check.
pub(crate) struct RustFile {
    /// The path relative to the root, with `/`.
    pub(crate) relative: String,
    /// The path to read.
    pub(crate) path: PathBuf,
}

/// Every `.rs` file under `root`, in path order. Skips `<root>/target/` and folders whose
/// name starts with `.`, and does not follow symbolic links (DES-0003 R-001).
pub(crate) fn rust_files(root: &Path) -> Result<Vec<RustFile>, RuleError> {
    let mut files = Vec::new();
    walk(root, "", &mut files)?;
    files.sort_by(|a, b| a.relative.cmp(&b.relative));
    Ok(files)
}

/// Adds the `.rs` files under `dir`, whose root-relative path is `relative`.
fn walk(dir: &Path, relative: &str, files: &mut Vec<RustFile>) -> Result<(), RuleError> {
    let unreadable = |error: io::Error| cannot_read(relative, &error);
    for entry in fs::read_dir(dir).map_err(unreadable)? {
        let entry = entry.map_err(unreadable)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let child = if relative.is_empty() {
            name.clone()
        } else {
            format!("{relative}/{name}")
        };
        // The entry's own type, so a symbolic link is neither a folder nor a file.
        let file_type = entry
            .file_type()
            .map_err(|error| cannot_read(&child, &error))?;
        let path = entry.path();
        if file_type.is_dir() {
            if !name.starts_with('.') && child != "target" {
                walk(&path, &child, files)?;
            }
        } else if file_type.is_file() && path.extension().is_some_and(|ext| ext == "rs") {
            files.push(RustFile {
                relative: child,
                path,
            });
        }
    }
    Ok(())
}

/// The error for a file or folder that cannot be read, named relative to the root.
pub(crate) fn cannot_read(relative: &str, error: &io::Error) -> RuleError {
    let shown = if relative.is_empty() { "." } else { relative };
    RuleError {
        reason: format!("cannot read `{shown}`: {error}"),
        help: None,
    }
}
