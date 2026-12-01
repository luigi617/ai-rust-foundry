use std::any::Any;
use std::panic::{self, AssertUnwindSafe};

use crate::rule::{CheckContext, Rule, RuleError, RuleOutcome};

/// Calls [`Rule::run`] and turns a panic or a blank reason into an error with a reason
/// (DES-0001 R-014).
pub(super) fn run_catching_panics(
    rule: &dyn Rule,
    ctx: &CheckContext<'_>,
) -> Result<RuleOutcome, RuleError> {
    match panic::catch_unwind(AssertUnwindSafe(|| rule.run(ctx))) {
        Ok(Ok(outcome)) => Ok(outcome),
        Ok(Err(error)) if error.reason.trim().is_empty() => Err(RuleError {
            reason: "rule returned an error without a reason".to_owned(),
            ..error
        }),
        Ok(Err(error)) => Err(error),
        Err(payload) => Err(RuleError {
            reason: panic_reason(payload.as_ref()),
            help: None,
        }),
    }
}

/// `rule crashed: <message>` for a `&str` or `String` payload, otherwise
/// `rule crashed`.
fn panic_reason(payload: &(dyn Any + Send)) -> String {
    let message = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str));
    match message {
        Some(message) => format!("rule crashed: {message}"),
        None => "rule crashed".to_owned(),
    }
}
