use clap::CommandFactory;

use super::{Cargo, usage};

// DES-0001 R-001.
#[test]
fn command_definition_is_valid() {
    Cargo::command().debug_assert();
}

// DES-0001 R-001: usage names the most specific command.
#[test]
fn usage_names_the_most_specific_command() {
    let args = |list: &[&str]| list.iter().map(Into::into).collect::<Vec<_>>();
    assert!(
        usage(&args(&["cargo-foundry", "foundry", "check", "--format"]))
            .starts_with("Usage: cargo foundry check")
    );
    assert!(
        usage(&args(&["cargo-foundry", "foundry", "nosuch"]))
            .starts_with("Usage: cargo foundry <COMMAND>")
    );
    assert!(usage(&args(&["cargo-foundry", "check"])).starts_with("Usage: cargo <COMMAND>"));
}
