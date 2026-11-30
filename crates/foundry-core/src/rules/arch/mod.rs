//! `arch.crate-dependency`: crate dependency boundaries (DES-0002).

mod check;
mod manifest;
mod metadata;

use std::fs;

use crate::config::Config;
use crate::rule::{
    CheckContext, DocSection, Level, ParamSpec, Rule, RuleDoc, RuleError, RuleId, RuleOutcome,
};

/// The note of a run with no boundaries (DES-0002 R-034).
const NO_BOUNDARIES: &str = "no architecture boundaries configured";

/// Workspace crates must not depend directly on crates that a boundary denies.
pub(crate) struct CrateDependency;

impl Rule for CrateDependency {
    fn id(&self) -> RuleId {
        RuleId::new("arch.crate-dependency")
    }

    fn default_level(&self) -> Level {
        Level::Deny
    }

    fn params(&self) -> &'static [ParamSpec] {
        &[]
    }

    fn has_locations(&self) -> bool {
        true
    }

    fn accepts_exceptions(&self) -> bool {
        true
    }

    fn disabled_notice(&self) -> Option<&'static str> {
        None
    }

    fn doc(&self) -> &'static RuleDoc {
        &DOC
    }

    fn run(&self, ctx: &CheckContext, config: &Config) -> Result<RuleOutcome, RuleError> {
        let boundaries = config.boundaries();
        // DES-0002 R-033 to R-035: nothing to check, so Cargo is not run.
        if boundaries.is_empty() {
            return Ok(RuleOutcome {
                notes: vec![NO_BOUNDARIES.to_owned()],
                ..RuleOutcome::default()
            });
        }
        let metadata = metadata::load(ctx)?;
        let findings =
            check::diagnostics(boundaries, &metadata, |path| fs::read_to_string(path).ok());
        Ok(RuleOutcome {
            findings,
            ..RuleOutcome::default()
        })
    }
}

/// The text printed by `cargo foundry explain arch.crate-dependency` (DES-0002 R-038).
static DOC: RuleDoc = RuleDoc {
    summary: "Workspace crates must not depend on crates that a boundary denies.",
    purpose: r#"
Checks the direct dependencies that each workspace crate declares in its `Cargo.toml`
against the `[[architecture.boundaries]]` in `foundry.toml`. Crate boundaries are the
strongest architecture tool Rust has: if `my-domain` does not list `my-infra`, the
compiler will not let it use `my-infra`. But one added line in `Cargo.toml` removes that
protection, and a reviewer can easily miss it in a large diff. This rule makes that line
a failing check.

Dependencies are read from `cargo metadata --format-version 1 --no-deps`, so Cargo's own
data decides what is a violation. This needs no network and runs no build scripts. A
boundary whose `from` matches no workspace crate is also reported, so renaming a crate
cannot quietly turn a boundary off. With no boundaries configured, the rule passes with
the note `no architecture boundaries configured`."#,
    sections: &[
        DocSection {
            title: "Boundaries",
            body: r#"
Each `[[architecture.boundaries]]` table has these keys:
  from         Pattern, required. The workspace crates the boundary applies to. Each
               `from` must be unique across boundaries.
  deny         Non-empty array of patterns, required. The crates that `from` crates must
               not depend on directly. They can be workspace or external crates.
  include-dev  Boolean, default `false`. Also check `[dev-dependencies]`.
  reason       Non-empty string, optional. Why the boundary exists. It is shown in
               diagnostics.
Any other key, a wrong type, an empty `deny` or `reason`, a bad pattern, or two boundaries
with the same `from` is a config error. Boundaries are numbered from 1 in file order."#,
        },
        DocSection {
            title: "Patterns",
            body: r#"
A pattern is a non-empty string of the characters `A-Z a-z 0-9 _ - *`. `*` matches zero
or more characters, and the pattern has to cover the whole name. Matching ignores ASCII
case and treats `-` and `_` as equal. For example, `my-api-*` matches `my-api-http` and
`My_Api_Grpc`, but not `my-api` or `other-my-api-x`. `*` alone matches every name.

`from` is matched against workspace member package names only. `deny` is matched against
each dependency's real package name, never against its rename key or library target
name, so `infra = { package = "my-infra" }` is still caught by a boundary on `my-infra`.
A `deny` entry that matches no dependency is normal and reports nothing."#,
        },
        DocSection {
            title: "Checked dependencies",
            body: r#"
Only direct dependencies declared by the depending crate are checked:
  - `[dependencies]` and `[build-dependencies]`: always;
  - `[dev-dependencies]`: only when the boundary sets `include-dev = true`;
  - optional dependencies: always, whatever features are enabled;
  - `[target.'cfg(...)'.dependencies]` and its build and dev forms: always, whatever the
    host platform;
  - inherited dependencies (`foo.workspace = true`): always.
Each declaration that breaks a boundary gives one diagnostic at its line in `Cargo.toml`.
It cites the first boundary in file order that the declaration breaks."#,
        },
        DocSection {
            title: "Scope of exceptions",
            body: r#"
An `[[exceptions]]` entry matches the whole `Cargo.toml` of the depending crate (or
`foundry.toml` for a boundary that matches no crate). So it also covers any forbidden
dependency added to that crate later. Use exact file paths, not `**`, and name the
allowed dependencies in the reason, for example:
  [[exceptions]]
  rule = "arch.crate-dependency"
  path = "crates/legacy/Cargo.toml"
  reason = "Allows legacy -> my-infra until #12""#,
        },
    ],
    fix: r#"
Remove the dependency from the crate's `Cargo.toml`, or move the code that needs it to a
crate that the boundary allows. For a boundary that matches no workspace crate, fix the
crate name or pattern in `from`, or remove the boundary in a reviewed change. Changing a
boundary or adding an exception is a policy change and needs its own review."#,
    limits: r#"
Not checked:
  - transitive dependencies (`a -> b -> c` when only `a -> c` is denied);
  - module or file boundaries inside a crate; use crates and visibility for those;
  - allow-lists ("`my-domain` may depend only on ...");
  - the dependency graph after feature or platform resolution;
  - code shared without a Cargo dependency (`include!`, `#[path]`, copied code, FFI,
    generated code);
  - third-party bans, licenses, duplicates and advisories; use cargo-deny for those.

Known bypasses:
  - an indirect path, for example a new crate `my-domain-helpers` that depends on
    `my-infra` and is used by `my-domain`; globs in `from` (`my-domain*`) reduce this;
  - renaming a denied crate when the `deny` entry is an exact name;
  - an exception on a `Cargo.toml` also covers later forbidden dependencies of that crate;
  - sharing code without a Cargo dependency."#,
    example: r#"
[rules]
"arch.crate-dependency" = "deny"

[[architecture.boundaries]]
from = "my-domain"
deny = ["my-infra", "my-api-*", "sqlx"]
reason = "Domain logic must stay free of I/O so it can be tested without a database."

[[architecture.boundaries]]
from = "my-api-*"
deny = ["my-infra-postgres"]
include-dev = true"#,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn config(body: &str) -> Config {
        Config::parse(&format!(
            "schema-version = 1\n[rules]\n\"integrity.policy-weakening\" = \"allow\"\n{body}"
        ))
        .unwrap_or_else(|errors| panic!("invalid test config: {errors:#?}"))
    }

    // DES-0002 T-033: R-033, R-034, R-035. A Cargo program that cannot start would
    // make the rule an error, so passing shows that Cargo was not run.
    #[test]
    fn no_boundaries_passes_without_running_cargo() {
        let ctx = CheckContext::new(".", "/does/not/exist/cargo");
        let outcome = CrateDependency
            .run(&ctx, &config(""))
            .expect("no Cargo call");
        assert!(outcome.findings.is_empty());
        assert_eq!(outcome.notes, [NO_BOUNDARIES]);
    }

    // DES-0002 T-021: R-020, R-022.
    #[test]
    fn cargo_that_cannot_start_is_an_error() {
        let root = tempfile::tempdir().expect("temporary directory");
        let ctx = CheckContext::new(root.path(), "/does/not/exist/cargo");
        let config = config("[[architecture.boundaries]]\nfrom = \"a\"\ndeny = [\"b\"]\n");
        let error = CrateDependency
            .run(&ctx, &config)
            .expect_err("cargo cannot start");
        assert!(
            error
                .reason
                .starts_with("could not run `/does/not/exist/cargo`: "),
            "{}",
            error.reason
        );
        assert!(error.reason.len() > "could not run `/does/not/exist/cargo`: ".len());
    }
}
