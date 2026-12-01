use super::*;

// DES-0001 R-002: an empty or unset $CARGO falls back to cargo on PATH.
#[test]
fn empty_or_unset_cargo_falls_back_to_cargo_on_path() {
    assert_eq!(cargo_program(None), "cargo");
    assert_eq!(cargo_program(Some(OsStr::new(""))), "cargo");
    assert_eq!(cargo_program(Some(OsStr::new("/opt/cargo"))), "/opt/cargo");
}

// DES-0001 R-004: a cargo that cannot start means no workspace root is found.
#[test]
fn a_program_that_cannot_start_is_an_error() {
    let err = locate_root(
        OsStr::new("/no/such/cargo-program"),
        Some(Path::new(".")),
        None,
    )
    .expect_err("program does not exist");
    assert!(
        err.starts_with("could not run `/no/such/cargo-program`: "),
        "{err}"
    );
}
