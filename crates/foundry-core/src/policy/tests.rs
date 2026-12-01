use std::borrow::Cow;

use super::{BaseFile, ChangeKind, DiffStatus, PolicyDiff};
use crate::config::Config;
use crate::registry::Registry;
use crate::rule::{Level, Param, ParamValue};
use crate::test_support::{self, Fake, fake};

/// `example.max-size` (warn; `limit = 500`, `name = "main"`), `example.no-todo` (deny)
/// and `example.off` (allow).
fn registry() -> Registry {
    let param = |name, default| Param { name, default };
    test_support::registry(vec![
        fake("example.no-todo"),
        Fake {
            default_level: Level::Warn,
            params: vec![
                param("limit", ParamValue::Integer(500)),
                param("name", ParamValue::String(Cow::Borrowed("main"))),
            ],
            ..fake("example.max-size")
        },
        Fake {
            default_level: Level::Allow,
            ..fake("example.off")
        },
    ])
}

fn parse<'r>(registry: &'r Registry, source: &str) -> Config<'r> {
    Config::parse(source, registry).unwrap_or_else(|errors| panic!("invalid: {errors:#?}"))
}

fn base(source: &str) -> BaseFile {
    BaseFile::Contents(source.as_bytes().to_vec())
}

fn diff(current: &str, base_source: &str) -> PolicyDiff {
    let registry = registry();
    PolicyDiff::compare(&parse(&registry, current), &base(base_source))
}

/// Each change as `(kind, line, base, message)`.
fn changes(diff: &PolicyDiff) -> Vec<(ChangeKind, Option<u32>, bool, String)> {
    diff.changes()
        .iter()
        .map(|c| (c.kind, c.line, c.base, c.message.clone()))
        .collect()
}

const V: &str = "schema-version = 1\n";

// DES-0002 T-003, R-002: a missing base is the default config, so a new exception is
// reported; a missing current file is the default config, so removed `deny` entries of
// rules with lower defaults are lowered levels at their base lines.
#[test]
fn a_missing_file_is_the_default_config() {
    let registry = registry();
    let current = parse(
        &registry,
        "schema-version = 1\n\n[[exceptions]]\nrule = \"example.no-todo\"\n\
         path = \"crates/**\"\nreason = \"later\"\n",
    );
    let diff = PolicyDiff::compare(&current, &BaseFile::Missing);
    assert_eq!(
        changes(&diff),
        [(
            ChangeKind::ExceptionAdded,
            Some(3),
            false,
            "new exception for `example.no-todo` on `crates/**`: \"later\"".to_owned()
        )]
    );
    assert!(diff.notes().is_empty());

    let default = Config::default_for(&registry);
    let old = "schema-version = 1\n[rules]\n\"example.max-size\" = \"deny\"\n\
               \"example.off\" = \"warn\"\n";
    let diff = PolicyDiff::compare(&default, &base(old));
    assert_eq!(
        changes(&diff),
        [
            (
                ChangeKind::LevelLowered,
                Some(3),
                true,
                "`example.max-size` lowered from deny to warn".to_owned()
            ),
            (
                ChangeKind::LevelLowered,
                Some(4),
                true,
                "`example.off` lowered from warn to allow".to_owned()
            ),
        ]
    );
}

// DES-0002 T-004, R-003: `deny` to `warn`, and a removed `deny` entry for a rule whose
// default is `warn`.
#[test]
fn lowered_levels_are_reported() {
    let lowered = diff(
        "schema-version = 1\n[rules]\n\"example.no-todo\" = \"warn\"\n",
        "schema-version = 1\n[rules]\n\"example.no-todo\" = \"deny\"\n",
    );
    assert_eq!(
        changes(&lowered),
        [(
            ChangeKind::LevelLowered,
            Some(3),
            false,
            "`example.no-todo` lowered from deny to warn".to_owned()
        )]
    );
    let removed = diff(
        V,
        "schema-version = 1\n[rules]\n\"example.max-size\" = \"deny\"\n",
    );
    assert_eq!(
        changes(&removed),
        [(
            ChangeKind::LevelLowered,
            Some(3),
            true,
            "`example.max-size` lowered from deny to warn".to_owned()
        )]
    );
    // A new entry below the default is at its current line.
    let listed = diff(
        "schema-version = 1\n[rules]\n\"example.no-todo\" = { level = \"allow\" }\n",
        V,
    );
    assert_eq!(changes(&listed)[0].1, Some(3));
}

const EXCEPTION_A: &str = "schema-version = 1\n[[exceptions]]\nrule = \"example.no-todo\"\n\
                           path = \"crates/a/**\"\nreason = \"later\"\n";

// DES-0002 T-005, R-004: an added exception, and a widened path.
#[test]
fn new_exception_pairs_are_reported() {
    let added = diff(EXCEPTION_A, V);
    assert_eq!(changes(&added).len(), 1);
    assert_eq!(added.changes()[0].kind, ChangeKind::ExceptionAdded);

    let widened = diff(
        &EXCEPTION_A.replace("crates/a/**", "crates/**"),
        EXCEPTION_A,
    );
    assert_eq!(
        changes(&widened),
        [(
            ChangeKind::ExceptionAdded,
            Some(2),
            false,
            "new exception for `example.no-todo` on `crates/**`: \"later\"".to_owned()
        )]
    );
}

// DES-0002 T-006, R-005: a parameter change in either direction is reported; a removed
// parameter is at its base line.
#[test]
fn changed_parameters_are_reported() {
    let config = |limit: &str| {
        format!(
            "schema-version = 1\n[rules]\n\"example.max-size\" = {{ level = \"warn\", limit = {limit} }}\n"
        )
    };
    for (to, message) in [
        (
            "800",
            "`example.max-size` parameter `limit` changed from 500 to 800",
        ),
        (
            "200",
            "`example.max-size` parameter `limit` changed from 500 to 200",
        ),
    ] {
        let changed = diff(&config(to), &config("500"));
        assert_eq!(
            changes(&changed),
            [(
                ChangeKind::ParameterChanged,
                Some(3),
                false,
                message.to_owned()
            )]
        );
    }
    let removed = diff(V, &config("800"));
    assert_eq!(
        changes(&removed),
        [(
            ChangeKind::ParameterChanged,
            Some(3),
            true,
            "`example.max-size` parameter `limit` changed from 800 to 500".to_owned()
        )]
    );
    let text = diff(
        "schema-version = 1\n[rules]\n\"example.max-size\" = { level = \"warn\", name = \"x\" }\n",
        V,
    );
    assert_eq!(
        text.changes()[0].message,
        "`example.max-size` parameter `name` changed from \"main\" to \"x\""
    );
}

// DES-0002 T-007, R-006: a raised level, a removed exception, a changed reason,
// reordered keys, table form and an explicit default are not weaker.
#[test]
fn stronger_and_equivalent_changes_pass() {
    let old = "schema-version = 1\n[rules]\n\"example.max-size\" = \"warn\"\n\
               \"example.no-todo\" = \"deny\"\n\n\
               [[exceptions]]\nrule = \"example.no-todo\"\npath = \"a/**\"\nreason = \"one\"\n\n\
               [[exceptions]]\nrule = \"example.no-todo\"\npath = \"b/**\"\nreason = \"two\"\n";
    let new = "schema-version = 1\n# reordered, with comments\n[rules]\n\
               \"example.no-todo\" = { level = \"deny\" }\n\
               \"example.max-size\" = { level = \"deny\", limit = 500 }\n\
               \"example.off\" = \"warn\"\n\n\
               [[exceptions]]\nreason = \"another reason\"\npath = \"b/**\"\n\
               rule = \"example.no-todo\"\n";
    let diff = diff(new, old);
    assert_eq!(changes(&diff), []);
    assert_eq!(diff.status(), DiffStatus::Passed);
}

// DES-0002 T-008, R-007: changes are sorted by line, then message; base lines last.
#[test]
fn changes_are_sorted_with_base_lines_last() {
    let old = "schema-version = 1\n\n[rules]\n\"example.no-todo\" = \"deny\"\n\n\n\n\n\
               \"example.max-size\" = \"deny\"\n";
    let new = "schema-version = 1\n\n[rules]\n\n\n\"example.no-todo\" = \"warn\"\n\
               \"example.off\" = { level = \"allow\", }\n";
    let diff = diff(new, old);
    assert_eq!(
        changes(&diff)
            .into_iter()
            .map(|(_, line, base, _)| (line, base))
            .collect::<Vec<_>>(),
        [(Some(6), false), (Some(9), true)]
    );

    let two = diff_two_on_one_line();
    let messages: Vec<&str> = two.changes().iter().map(|c| c.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "`example.max-size` lowered from warn to allow",
            "`example.max-size` parameter `limit` changed from 500 to 9",
        ]
    );
}

/// A lowered level and a changed parameter on the same line.
fn diff_two_on_one_line() -> PolicyDiff {
    diff(
        "schema-version = 1\n[rules]\n\"example.max-size\" = { level = \"allow\", limit = 9 }\n",
        V,
    )
}

// DES-0002 R-008: the status follows the changes; notes do not change it.
#[test]
fn status_follows_the_changes() {
    assert_eq!(diff(V, V).status(), DiffStatus::Passed);
    assert_eq!(diff(EXCEPTION_A, V).status(), DiffStatus::Weaker);
    assert_eq!(diff(V, "not toml").status(), DiffStatus::Passed);
}

// DES-0002 T-012, R-010: a base file this Foundry cannot read is the default config,
// with one note.
#[test]
fn an_unreadable_base_is_the_default_config_with_a_note() {
    let registry = registry();
    // Lower than the default, so the change shows that the default config is the base.
    let current = parse(
        &registry,
        "schema-version = 1\n[rules]\n\"example.no-todo\" = \"allow\"\n",
    );
    let cases = [
        base("schema-version = 1\n[rules\n"),
        base("schema-version = 2\n"),
        base("schema-version = 1\n[rules]\n\"example.no-todo\" = \"never\"\n"),
        BaseFile::Contents(b"schema-version = 1\n\xff\n".to_vec()),
        BaseFile::Unreadable("git cannot show it".to_owned()),
    ];
    for file in cases {
        let diff = PolicyDiff::compare(&current, &file);
        assert_eq!(diff.notes().len(), 1, "{file:?}: {:?}", diff.notes());
        assert!(
            diff.notes()[0].ends_with("so the default config is used as the base"),
            "{}",
            diff.notes()[0]
        );
        assert_eq!(
            changes(&diff),
            [(
                ChangeKind::LevelLowered,
                Some(3),
                false,
                "`example.no-todo` lowered from deny to allow".to_owned()
            )],
            "{file:?}"
        );
    }
    let diff = PolicyDiff::compare(&current, &base("schema-version = 1\n[rules\n"));
    assert!(
        diff.notes()[0].starts_with(
            "the base `foundry.toml` is not valid for this version of Foundry on line 2 \
             (invalid TOML"
        ),
        "{}",
        diff.notes()[0]
    );
}

// DES-0002 T-012, R-010: base entries for unknown rules are skipped, one note each; the
// rest of the base still counts.
#[test]
fn unknown_rules_in_the_base_are_skipped_with_a_note() {
    let old = "schema-version = 1\n[rules]\n\"example.gone\" = \"deny\"\n\
               \"example.no-todo\" = \"deny\"\n\n\
               [[exceptions]]\nrule = \"example.old\"\npath = \"a/**\"\nreason = \"r\"\n";
    let diff = diff(
        "schema-version = 1\n[rules]\n\"example.no-todo\" = \"warn\"\n",
        old,
    );
    assert_eq!(
        diff.notes(),
        [
            "the base `foundry.toml` names unknown rule ID `example.gone` on line 3; that entry \
             is skipped",
            "the base `foundry.toml` names unknown rule ID `example.old` on line 7; that entry \
             is skipped",
        ]
    );
    assert_eq!(diff.changes().len(), 1);
    assert_eq!(diff.changes()[0].kind, ChangeKind::LevelLowered);
}

// DES-0002 R-010: a base parameter this Foundry does not know is skipped like an
// unknown rule, so the rest of the base still counts. When the base is rejected for
// another error, the note names that error, not the unknown rule.
#[test]
fn unknown_parameters_in_the_base_are_skipped_with_a_note() {
    let old = "schema-version = 1\n[rules]\n\"example.no-todo\" = \"deny\"\n\
               \"example.max-size\" = { level = \"deny\", gone = 1 }\n";
    let skipped = diff(
        "schema-version = 1\n[rules]\n\"example.no-todo\" = \"warn\"\n",
        old,
    );
    assert_eq!(
        skipped.notes(),
        [
            "the base `foundry.toml` names unknown parameter `gone` for rule \
          `example.max-size` on line 4; that entry is skipped"
        ]
    );
    assert_eq!(
        changes(&skipped)
            .into_iter()
            .map(|(_, _, _, message)| message)
            .collect::<Vec<_>>(),
        [
            "`example.no-todo` lowered from deny to warn",
            "`example.max-size` lowered from deny to warn",
        ]
    );

    let bad = "schema-version = 1\n[rules]\n\"example.gone\" = \"deny\"\n\
               \"example.no-todo\" = \"never\"\n";
    let rejected = diff(V, bad);
    assert_eq!(
        rejected.notes(),
        [
            "the base `foundry.toml` is not valid for this version of Foundry on line 4 \
          (invalid level \"never\"; the allowed levels are \"allow\", \"warn\" and \"deny\"), \
          so the default config is used as the base"
        ]
    );
}

// DES-0002 R-004: control characters in a new exception's path are escaped, so the
// path cannot hide or split the change in the report.
#[test]
fn control_characters_in_a_path_are_escaped() {
    let current = "schema-version = 1\n\n[[exceptions]]\nrule = \"example.no-todo\"\n\
                   path = \"crates/\\u001bx\\r\\n/**\"\nreason = \"r\"\n";
    let diff = diff(current, V);
    assert_eq!(
        diff.changes()[0].message,
        r#"new exception for `example.no-todo` on `crates/\u{1b}x\r\n/**`: "r""#
    );
}
