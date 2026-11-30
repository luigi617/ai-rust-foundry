//! End-to-end tests of `cargo foundry explain` (DES-0001 R-012, R-013, R-014).

use assert_cmd::Command;
use predicates::prelude::*;

const RULE_IDS: [&str; 5] = [
    "arch.crate-dependency",
    "integrity.policy-weakening",
    "tool.clippy",
    "tool.fmt",
    "tool.test",
];

/// Runs `cargo foundry explain <args>` outside any Cargo workspace, with a `$CARGO` that
/// cannot start, to show that `explain` needs neither a workspace nor Cargo.
fn explain(args: &[&str]) -> assert_cmd::assert::Assert {
    let dir = tempfile::tempdir().expect("temporary directory");
    Command::cargo_bin("cargo-foundry")
        .expect("binary is built")
        .current_dir(dir.path())
        .env("CARGO", dir.path().join("no-such-cargo"))
        .arg("foundry")
        .arg("explain")
        .args(args)
        .assert()
}

/// The explanation of one rule, which must succeed with nothing on stderr.
fn explanation(id: &str) -> String {
    let output = explain(&[id]).success().stderr("").get_output().clone();
    String::from_utf8(output.stdout).expect("UTF-8 output")
}

// DES-0001 T-007
#[test]
fn explains_every_known_rule() {
    for id in RULE_IDS {
        let rule = foundry_core::registry::find(id).expect("known rule");
        let text = explanation(id);
        assert!(text.starts_with(&format!("{id}: ")), "{text}");
        for heading in ["\nPurpose:\n", "\nHow to fix:\n", "\nExample:\n"] {
            assert!(text.contains(heading), "{id}: no {heading:?} in\n{text}");
        }
        // DES-0001 R-025: the default level shown is the one `check` uses.
        let default = format!("\nDefault level: {}\n", rule.default_level());
        assert!(text.contains(&default), "{id}: {text}");
        assert!(text.contains("\nParameters:"), "{id}: {text}");
        let example = text.split("\nExample:\n").nth(1).unwrap_or_default();
        assert!(example.contains(&format!("\"{id}\" = ")), "{id}: {example}");
    }
}

// DES-0001 T-007: parameters are shown.
#[test]
fn shows_parameters() {
    assert!(explanation("tool.fmt").contains("\nParameters: none\n"));
    let text = explanation("integrity.policy-weakening");
    assert!(
        text.contains("\nParameters:\n  base (string, required unless the level is `allow`)\n")
    );
}

// DES-0001 T-008
#[test]
fn unknown_rule_lists_every_known_id() {
    let mut stderr = predicate::str::contains("unknown rule ID `tool.fmtt`").boxed();
    for id in RULE_IDS {
        stderr = stderr.and(predicate::str::contains(id)).boxed();
    }
    explain(&["tool.fmtt"])
        .code(2)
        .stdout(predicate::str::is_empty())
        .stderr(stderr);
}

// DES-0002 T-038
#[test]
fn explains_crate_dependency_boundaries() {
    let text = explanation("arch.crate-dependency");
    for needle in [
        "from ",
        "deny ",
        "include-dev ",
        "reason ",
        "`*` matches zero",
        "`[dependencies]` and `[build-dependencies]`: always",
        "`[dev-dependencies]`: only when",
        "optional dependencies: always",
        "Not checked:",
        "transitive dependencies",
        "Known bypasses:",
        "[[architecture.boundaries]]\n",
    ] {
        assert!(text.contains(needle), "no {needle:?} in\n{text}");
    }
}

// DES-0003 T-024
#[test]
fn warns_that_clippy_and_test_run_project_code() {
    for id in ["tool.clippy", "tool.test"] {
        let text = explanation(id);
        assert!(
            text.contains("compiles and runs project code"),
            "{id}: {text}"
        );
        assert!(
            text.contains("untrusted code outside a sandbox"),
            "{id}: {text}"
        );
    }
}

// DES-0004 R-009, DES-0003 R-026
#[test]
fn shows_whether_exceptions_are_accepted() {
    for id in [
        "integrity.policy-weakening",
        "tool.clippy",
        "tool.fmt",
        "tool.test",
    ] {
        let text = explanation(id);
        assert!(text.contains("\nExceptions: not accepted"), "{id}: {text}");
    }
    let text = explanation("arch.crate-dependency");
    assert!(text.contains("\nExceptions: accepted\n"), "{text}");
}
