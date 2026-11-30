//! The MVP rules. Each submodule holds one rule family and its documentation.

pub(crate) mod arch;
pub(crate) mod integrity;
pub(crate) mod tool;

use crate::rule::{RuleError, RuleOutcome};

/// The result of a rule whose behavior is not built yet. It is an `error`, never a pass.
fn not_implemented() -> Result<RuleOutcome, RuleError> {
    Err(RuleError {
        reason: "not implemented yet".to_owned(),
        help: None,
    })
}
