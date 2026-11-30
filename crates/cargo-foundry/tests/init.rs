//! End-to-end tests of `cargo foundry init` (DES-0001 section 3.2.1, R-008 to R-011).

#![cfg(unix)]

mod support;

use std::fs;

use foundry_core::config::INIT_TEMPLATE;
use predicates::prelude::*;
use support::{Fixture, is_empty_dir, json_document};

const RULES: [&str; 5] = [
    "arch.crate-dependency",
    "integrity.policy-weakening",
    "tool.clippy",
    "tool.fmt",
    "tool.test",
];

// DES-0001 T-005
#[test]
fn init_creates_a_valid_file_that_lists_every_rule() {
    let fixture = Fixture::new();
    fixture.foundry(&["init"]).assert().code(0);

    let written = fs::read_to_string(fixture.root().join("foundry.toml")).expect("created");
    assert_eq!(written, INIT_TEMPLATE);
    for rule in RULES {
        assert!(
            written.contains(&format!("\"{rule}\" = \"deny\""))
                || written.contains(&format!("\"{rule}\" = {{ level = \"deny\"")),
            "`{rule}` is not listed with an explicit level:\n{written}"
        );
    }

    let output = fixture
        .foundry(&["check", "--format", "json"])
        .output()
        .expect("run check");
    assert_ne!(output.status.code(), Some(2));
    let report = json_document(&output.stdout);
    assert_ne!(report["status"], "config-error", "{report}");
    let mut ids: Vec<&str> = report["results"]
        .as_array()
        .expect("results")
        .iter()
        .map(|result| result["rule"].as_str().expect("rule ID"))
        .collect();
    ids.sort_unstable();
    assert_eq!(ids, RULES);
}

// DES-0001 T-006
#[test]
fn init_refuses_to_overwrite_an_existing_file() {
    let custom = "# my own policy\nschema-version = 1\n";
    let fixture = Fixture::with_config(custom);
    let path = fixture.root().join("foundry.toml");

    fixture
        .foundry(&["init"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(path.display().to_string()));

    assert_eq!(fs::read(&path).expect("still there"), custom.as_bytes());
}

// DES-0001 R-010 and section 4: a symlink at the path is never followed for writing.
#[test]
fn init_does_not_write_through_a_symlink() {
    let fixture = Fixture::new();
    let target = fixture.path("elsewhere/target.toml");
    std::os::unix::fs::symlink(&target, fixture.root().join("foundry.toml")).expect("symlink");

    fixture.foundry(&["init"]).assert().code(2);

    assert!(!target.exists());
}

// DES-0001 T-002 (the `init` part)
#[test]
fn init_writes_the_root_file_from_a_member_crate() {
    let fixture = Fixture::new();
    let stray = "this is = not [valid\n";
    fixture.write("ws/crates/a/foundry.toml", stray);
    let root_file = fixture.root().join("foundry.toml");

    fixture
        .foundry(&["init"])
        .current_dir(fixture.root().join("crates/a"))
        .assert()
        .code(0);
    assert_eq!(
        fs::read_to_string(&root_file).expect("created"),
        INIT_TEMPLATE
    );
    fs::remove_file(&root_file).expect("delete");

    let manifest = fixture.root().join("crates/a/Cargo.toml");
    let manifest = manifest.to_str().expect("UTF-8 path");
    fixture
        .foundry(&["init", "--manifest-path", manifest])
        .current_dir(fixture.path("elsewhere"))
        .assert()
        .code(0);
    assert_eq!(
        fs::read_to_string(&root_file).expect("created"),
        INIT_TEMPLATE
    );

    assert_eq!(
        fs::read_to_string(fixture.path("ws/crates/a/foundry.toml")).expect("stray file"),
        stray
    );
    assert!(is_empty_dir(&fixture.path("elsewhere")));
}

// DES-0001 T-003 (the `init` part)
#[test]
fn init_outside_a_cargo_project_creates_nothing() {
    let fixture = Fixture::new();
    let empty = fixture.path("elsewhere");

    fixture
        .foundry(&["init"])
        .current_dir(&empty)
        .assert()
        .code(2)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("no Cargo workspace found"));

    assert!(is_empty_dir(&empty));
}
