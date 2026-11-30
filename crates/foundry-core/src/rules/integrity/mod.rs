//! `integrity.policy-weakening`: protecting the policy from weakening (DES-0004).
//!
//! The rule reads `foundry.toml` at the git revision `base` ([`git`]), parses it with
//! the same validation as the current config, and reports every weakening
//! ([`compare`]).

mod compare;
mod git;

use crate::config::{CONFIG_FILE, Config, ConfigError};
use crate::rule::{
    CheckContext, DocSection, Level, ParamSpec, ParamType, ParamValue, Rule, RuleDoc, RuleError,
    RuleId, RuleOutcome,
};
use git::BaseFile;

/// The note of a policy that does not exist at base (R-012).
const INTRODUCED: &str = "policy introduced; no base version to compare";

/// Changes to `foundry.toml` must not weaken the policy compared with a git base ref.
pub(crate) struct PolicyWeakening;

/// The rule's parameters (DES-0004 3.1, R-007).
static PARAMS: [ParamSpec; 1] = [ParamSpec {
    name: "base",
    ty: ParamType::String,
    required: true,
    description: r#"
The git revision to compare with, for example `origin/main`. It must not be empty or
start with `-`."#,
}];

impl Rule for PolicyWeakening {
    fn id(&self) -> RuleId {
        RuleId::new("integrity.policy-weakening")
    }

    fn default_level(&self) -> Level {
        Level::Deny
    }

    fn params(&self) -> &'static [ParamSpec] {
        &PARAMS
    }

    fn has_locations(&self) -> bool {
        true
    }

    // DES-0004 R-009: one exception on `foundry.toml` would hide every future weakening.
    fn accepts_exceptions(&self) -> bool {
        false
    }

    // DES-0004 R-029.
    fn disabled_notice(&self) -> Option<&'static str> {
        Some("integrity.policy-weakening is disabled: policy changes are not checked")
    }

    fn doc(&self) -> &'static RuleDoc {
        &DOC
    }

    // DES-0004 R-007: `base` is passed to git, so it must not be read as an option.
    fn check_param(&self, name: &str, value: &ParamValue) -> Result<(), String> {
        match (name, value.as_str()) {
            ("base", Some("")) => Err("`base` must not be empty".to_owned()),
            ("base", Some(base)) if base.starts_with('-') => Err(format!(
                "`base` must not start with `-`, so that git cannot read {base:?} as an option"
            )),
            _ => Ok(()),
        }
    }

    fn run(&self, ctx: &CheckContext) -> Result<RuleOutcome, RuleError> {
        // R-006: the current policy is the file loaded for this run, not `HEAD`.
        let current = ctx
            .policy()
            .ok_or_else(|| internal("no policy was loaded"))?;
        let base = current
            .rule(self.id())
            .and_then(|rule| rule.params.get("base"))
            .and_then(ParamValue::as_str)
            .ok_or_else(|| internal("the parameter `base` is missing"))?;
        let (commit, bytes) = match git::read_base(ctx.root(), base)? {
            BaseFile::Absent => {
                return Ok(RuleOutcome {
                    notes: vec![INTRODUCED.to_owned()],
                    ..RuleOutcome::default()
                });
            }
            BaseFile::Present { commit, bytes } => (commit, bytes),
        };
        let base_policy = parse_base(base, &commit, bytes)?;
        Ok(RuleOutcome {
            findings: compare::weakenings(&base_policy, current),
            notes: Vec::new(),
            // R-025: lowering this rule cannot weaken its own result.
            level_override: base_policy
                .rule(self.id())
                .and_then(|rule| rule.level.enabled()),
        })
    }
}

/// An error that config validation should have made impossible.
fn internal(reason: &str) -> RuleError {
    RuleError {
        reason: format!("{reason}; this is a bug in Foundry"),
        help: None,
    }
}

/// Decodes and validates the base `foundry.toml` (R-014).
fn parse_base(base: &str, commit: &str, bytes: Vec<u8>) -> Result<Config, RuleError> {
    let at = format!("`{CONFIG_FILE}` at {base:?} (commit {commit})");
    let help = Some(format!(
        "Fix `{CONFIG_FILE}` on the base branch, or set `base` to a revision with a valid \
         policy."
    ));
    let source = String::from_utf8(bytes).map_err(|_| RuleError {
        reason: format!("{at} is not valid UTF-8"),
        help: help.clone(),
    })?;
    Config::parse(&source).map_err(|errors| RuleError {
        reason: format!(
            "{at} is not a valid policy:\n{}",
            errors.iter().map(describe).collect::<Vec<_>>().join("\n")
        ),
        help,
    })
}

/// One base config error as `line:column: key: message`, leaving out unknown parts.
fn describe(error: &ConfigError) -> String {
    let mut text = String::new();
    if let Some(line) = error.line {
        text.push_str(&format!("{line}:"));
        if let Some(column) = error.column {
            text.push_str(&format!("{column}:"));
        }
        text.push(' ');
    }
    if let Some(key) = &error.key {
        text.push_str(&format!("{key}: "));
    }
    text.push_str(&error.message);
    text
}

/// The text printed by `cargo foundry explain integrity.policy-weakening`.
static DOC: RuleDoc = RuleDoc {
    summary: "`foundry.toml` must not be weaker than at the git base ref.",
    purpose: r#"
Compares the `foundry.toml` on disk, including uncommitted edits, with its version at the
git revision `base`, and reports every change that weakens the policy. The easiest way to
make a failing check pass is often to lower a rule, add an exception or delete a
boundary. This rule makes that shortcut a visible, failing result, locally and in CI.

The base version is read with local git only: Foundry never fetches and never changes the
repository. If `foundry.toml` does not exist at `base`, the rule passes with the note
`policy introduced; no base version to compare`. If the comparison cannot be done (git is
missing, the workspace is not in a git work tree, `base` does not resolve to a commit, or
the base file cannot be read or is not a valid policy), the result is `error`, never
`passed`.

Lowering this rule's own level cannot weaken its result: the stronger of its level at
`base` and its current level is used."#,
    sections: &[DocSection {
        title: "Reported weakenings",
        body: r#"
Each of these changes, compared with base, gives one diagnostic at `foundry.toml`:
  - a rule's effective level (its explicit level, or its default when it is not listed)
    is lower than at base;
  - a boundary no longer denies a pattern it denied at base: a removed boundary or `deny`
    entry, or a rewritten `from` or entry;
  - `include-dev` is turned off for a boundary pair that had it at base;
  - a new exception, identified by its `rule` and `path` (a rewritten path is new);
  - `schema-version` changed.
Patterns and paths are compared as text, so a rewrite that is actually stricter is still
reported. Raising a level, adding rules, boundaries or `deny` entries, turning
`include-dev` on, removing exceptions, editing only an exception's reason, and formatting
changes are not reported."#,
    }],
    fix: r#"
Undo the weakening and fix the code instead: restore the level, the boundary or
`include-dev`, or remove the new exception. If the change is intentional, put it in its
own pull request for review by the owners of `foundry.toml` (for example through
CODEOWNERS and branch protection), and merge it with the repository's normal override for
a known, expected failure.

If the result is `error` because `base` does not resolve, fetch the base ref, for example
with `git fetch origin main`, or use `fetch-depth: 0` in CI."#,
    limits: r#"
Foundry reports weakenings; it does not prevent them. Not detected:
  - turning this rule off with `"allow"` (the disabled notice keeps it visible);
  - changing `base`, for example to `"HEAD"`;
  - moving the workspace to a path where `foundry.toml` did not exist at base;
  - deleting `foundry.toml` (`cargo foundry check` then fails with a config error);
  - weakening outside `foundry.toml`: `#[allow]` attributes, `clippy.toml`, `rustfmt.toml`,
    `[lints]` tables, ignored or deleted tests, and CI workflow edits;
  - a stale local `base`; fetch it before the check.
CODEOWNERS on `foundry.toml` and the CI files is the approval gate for these."#,
    example: r#"
[rules]
"integrity.policy-weakening" = { level = "deny", base = "origin/main" }"#,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_without_a_loaded_policy_is_an_error() {
        let error = PolicyWeakening
            .run(&CheckContext::new(".", "cargo"))
            .expect_err("no policy");
        assert!(error.reason.contains("no policy was loaded"), "{error:?}");
    }

    // DES-0004 R-014: the error names the base commit and every parse error.
    #[test]
    fn an_invalid_base_names_the_commit_and_the_errors() {
        let error = parse_base(
            "main",
            "abc123",
            b"schema-version = 1\ncolour = 1\n".to_vec(),
        )
        .expect_err("invalid base");
        assert!(
            error
                .reason
                .starts_with("`foundry.toml` at \"main\" (commit abc123) is not a valid policy:\n"),
            "{error:?}"
        );
        assert!(
            error.reason.contains("2:1: colour: unknown key `colour`"),
            "{error:?}"
        );
        assert!(error.help.is_some());

        let error = parse_base("main", "abc123", vec![0xff]).expect_err("not UTF-8");
        assert!(error.reason.ends_with("is not valid UTF-8"), "{error:?}");
    }
}
