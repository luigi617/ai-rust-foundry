use super::{Config, registry};

// DES-0001 R-009: an unreadable file is one error without a position.
#[test]
fn load_reports_invalid_utf8_and_unreadable_files() {
    let registry = registry();
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(
        dir.path().join("foundry.toml"),
        b"schema-version = 1\n\xff\n",
    )
    .expect("write");
    let errors = Config::load(dir.path(), &registry).expect_err("not UTF-8");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].file.as_deref(), Some("foundry.toml"));
    assert_eq!(errors[0].message, "`foundry.toml` is not valid UTF-8");

    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::create_dir(dir.path().join("foundry.toml")).expect("create dir");
    let errors = Config::load(dir.path(), &registry).expect_err("a directory");
    assert_eq!(errors.len(), 1);
    assert!(
        errors[0].message.starts_with("cannot read `foundry.toml`"),
        "{}",
        errors[0].message
    );
}

// DES-0001 R-005, R-008: only a missing `foundry.toml` gives the default config; a
// dangling symlink of that name is a config error.
#[cfg(unix)]
#[test]
fn dangling_symlink_is_a_config_error() {
    let registry = registry();
    let dir = tempfile::tempdir().expect("temp dir");
    std::os::unix::fs::symlink(
        dir.path().join("missing.toml"),
        dir.path().join("foundry.toml"),
    )
    .expect("create symlink");
    let errors = Config::load(dir.path(), &registry).expect_err("dangling symlink");
    assert_eq!(errors.len(), 1);
    assert!(
        errors[0].message.starts_with("cannot read `foundry.toml`"),
        "{}",
        errors[0].message
    );
}
