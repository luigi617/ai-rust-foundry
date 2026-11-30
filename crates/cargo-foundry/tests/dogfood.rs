//! Tests of Foundry's own policy: the `foundry.toml` at the root of this repository.
//!
//! CI runs the full `cargo foundry check` on this repository. These tests keep the
//! policy honest from `cargo test` too, without starting the `tool.*` rules, which would
//! run `cargo test` again from inside it.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use foundry_core::config::Config;
use foundry_core::{CheckContext, CheckOptions, Level, RuleId, Status, registry};

const ARCH: RuleId = RuleId::new("arch.crate-dependency");

/// The root of this repository's Cargo workspace.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn repo_config() -> Config {
    match Config::load(&repo_root()) {
        Ok(config) => config,
        Err(errors) => panic!("the repository's foundry.toml is invalid: {errors:#?}"),
    }
}

// DES-0001 R-008, R-009: the policy started from `init` keeps every rule explicit and
// at `deny`.
#[test]
fn repository_policy_lists_every_rule_at_deny() {
    let config = repo_config();
    for id in registry::ids() {
        let Some(rule) = config.rule(id) else {
            panic!("`{id}` has no resolved config");
        };
        assert_eq!(rule.level, Level::Deny, "`{id}`");
        assert!(rule.line.is_some(), "`{id}` is not listed explicitly");
    }
}

// DES-0002 section 3.2: the library must never depend on the CLI.
#[test]
fn repository_policy_keeps_the_core_free_of_the_cli() {
    let config = repo_config();
    let boundary = config
        .boundaries()
        .iter()
        .find(|boundary| boundary.from.as_str() == "foundry-core");
    let Some(boundary) = boundary else {
        panic!("no boundary from `foundry-core`");
    };
    assert!(
        boundary
            .deny
            .iter()
            .any(|pattern| pattern.as_str() == "cargo-foundry")
    );
    assert!(boundary.reason.is_some(), "the boundary has no reason");
}

// DES-0002 R-033, R-031: the repository's own crates respect its boundaries, and no
// boundary is stale.
#[test]
fn repository_passes_its_architecture_boundaries() {
    let config = repo_config();
    let cargo = std::env::var_os("CARGO")
        .filter(|cargo| !cargo.is_empty())
        .unwrap_or_else(|| OsString::from("cargo"));
    let ctx = CheckContext::new(repo_root(), cargo).with_policy(config.clone());
    let skip: BTreeSet<RuleId> = registry::ids().filter(|id| *id != ARCH).collect();
    let report = foundry_core::check(&config, &ctx, &CheckOptions { skip });

    let Some(result) = report.results().iter().find(|result| result.rule() == ARCH) else {
        panic!("no result for `{ARCH}`");
    };
    assert_eq!(result.status(), Status::Passed, "{:#?}", result.error());
    assert!(result.diagnostics().is_empty());
    assert!(result.notes().is_empty(), "{:?}", result.notes());
}
