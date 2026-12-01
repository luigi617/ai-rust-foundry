use crate::config::Exception;
use crate::report::{Diagnostic, Excepted};
use crate::rule::{EnabledLevel, Location, Problem, RuleId};

/// Turns a problem into a diagnostic, excepted by the first matching exception in file
/// order (DES-0001 R-017). A problem without a file is never excepted (DES-0001 R-018).
pub(super) fn diagnose(
    rule: RuleId,
    level: EnabledLevel,
    problem: Problem,
    exceptions: &[Exception],
    used: &mut [bool],
) -> Diagnostic {
    let excepted = problem
        .location
        .as_ref()
        .and_then(|Location { file, .. }| {
            exceptions
                .iter()
                .position(|e| e.rule() == rule && e.matches(file))
        })
        .map(|index| {
            used[index] = true;
            Excepted {
                reason: exceptions[index].reason().to_owned(),
                index,
            }
        });
    Diagnostic {
        rule,
        level,
        message: problem.message,
        location: problem.location,
        help: problem.help,
        output: problem.output,
        excepted,
    }
}
