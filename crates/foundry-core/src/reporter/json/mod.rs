mod config_errors;
mod explain;
mod policy_diff;
mod report;

use std::io::{self, Write};

use serde::Serialize;

pub use config_errors::write_config_errors;
pub use explain::write_explanation;
pub use policy_diff::write_policy_diff;
pub use report::write_report;

/// The output schema version written as the top-level `schema-version`.
const SCHEMA_VERSION: u32 = 1;

fn write_document(document: &impl Serialize, out: &mut impl Write) -> io::Result<()> {
    serde_json::to_writer_pretty(&mut *out, document)?;
    out.write_all(b"\n")
}
