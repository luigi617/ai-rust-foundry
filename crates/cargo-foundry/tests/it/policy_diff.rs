use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use cargo_foundry::Env;
use predicates::prelude::*;
use serde_json::{Value, json};

use crate::rules;
use crate::support::{Fixture, Run, binary, git_in, run};

/// The `(kind, rule, message)` of each change in a JSON policy diff.
fn changes(document: &Value) -> Vec<(String, String, String)> {
    document["changes"]
        .as_array()
        .expect("changes")
        .iter()
        .map(|change| {
            let text = |key: &str| change[key].as_str().expect("string").to_owned();
            (text("kind"), text("rule"), text("message"))
        })
        .collect()
}

/// The messages of each change in a JSON policy diff.
fn messages(document: &Value) -> Vec<String> {
    changes(document).into_iter().map(|(_, _, m)| m).collect()
}

/// The single error of a JSON policy diff that did not run.
fn single_error(document: &Value) -> &Value {
    assert_eq!(document["status"], "error", "{document:#}");
    let errors = document["errors"].as_array().expect("errors");
    assert_eq!(errors.len(), 1, "{document:#}");
    &errors[0]
}

const RULES: &str = "schema-version = 1\n\n[rules]\n";

/// A config with `[rules]` entries `lines`.
fn config(lines: &[&str]) -> String {
    let mut text = RULES.to_owned();
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    text
}

// DES-0002 T-001: no `--base`, and `--format xml`.
#[test]
fn bad_arguments_are_usage_errors() {
    for args in [
        &["policy-diff"][..],
        &["policy-diff", "--base", "main", "--format", "xml"],
        &["policy-diff", "--base"],
    ] {
        binary(args)
            .assert()
            .code(2)
            .stdout(predicate::str::is_empty())
            .stderr(
                predicate::str::starts_with("error:")
                    .and(predicate::str::contains("Usage: cargo foundry policy-diff")),
            );
    }
    binary(&["policy-diff", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--base <REV>"));
}

// DES-0002 T-002: changes on the branch and uncommitted changes count; a change on
// `REV` after the branch point does not, even one that raises a level there.
#[test]
fn the_merge_base_is_compared() {
    let base = config(&[
        "\"test.fails\" = \"deny\"",
        "\"test.note\" = \"deny\"",
        "\"test.params\" = \"warn\"",
        "\"test.pass\" = \"deny\"",
    ]);
    let fixture = Fixture::repo(Some(&base));
    fixture.git(&["checkout", "-q", "-b", "feature"]);

    fixture.git(&["checkout", "-q", "main"]);
    fixture.write_config(&base.replace(
        "\"test.note\" = \"deny\"\n\"test.params\" = \"warn\"",
        "\"test.note\" = \"warn\"\n\"test.params\" = \"deny\"",
    ));
    fixture.commit("lower test.note and raise test.params on main");

    fixture.git(&["checkout", "-q", "feature"]);
    let branch = base.replace("\"test.pass\" = \"deny\"", "\"test.pass\" = \"warn\"");
    fixture.write_config(&branch);
    fixture.commit("lower test.pass on the branch");
    fixture
        .write_config(&branch.replace("\"test.fails\" = \"deny\"", "\"test.fails\" = \"allow\""));

    let document = fixture.policy_diff_json(&rules::all(), "main", 1);
    assert_eq!(
        messages(&document),
        [
            "`test.fails` lowered from deny to allow",
            "`test.pass` lowered from deny to warn",
        ]
    );
}

// DES-0002 T-003: a base without `foundry.toml` is the default config; so is a current
// workspace without one.
#[test]
fn a_missing_file_counts_as_the_default_config() {
    let fixture = Fixture::repo(None);
    fixture.write_config(
        "schema-version = 1\n\n[[exceptions]]\nrule = \"test.pass\"\npath = \"crates/**\"\n\
         reason = \"later\"\n",
    );
    let document = fixture.policy_diff_json(&rules::all(), "main", 1);
    assert_eq!(
        changes(&document),
        [(
            "exception-added".to_owned(),
            "test.pass".to_owned(),
            "new exception for `test.pass` on `crates/**`: \"later\"".to_owned()
        )]
    );

    let fixture = Fixture::repo(Some(&config(&[
        "\"test.off\" = \"deny\"",
        "\"test.params\" = \"deny\"",
    ])));
    fs::remove_file(fixture.root().join("foundry.toml")).expect("delete foundry.toml");
    let document = fixture.policy_diff_json(&rules::all(), "main", 1);
    assert_eq!(
        messages(&document),
        [
            "`test.off` lowered from deny to allow",
            "`test.params` lowered from deny to warn",
        ]
    );
}

// DES-0002 T-004: `deny` to `warn`, and a removed `deny` entry of a rule whose default
// is `warn`; one change each.
#[test]
fn lowered_levels_are_reported() {
    let fixture = Fixture::repo(Some(&config(&[
        "\"test.params\" = \"deny\"",
        "\"test.pass\" = \"deny\"",
    ])));
    fixture.write_config(&config(&["\"test.pass\" = \"warn\""]));
    let document = fixture.policy_diff_json(&rules::all(), "main", 1);
    assert_eq!(
        changes(&document),
        [
            (
                "level-lowered".to_owned(),
                "test.pass".to_owned(),
                "`test.pass` lowered from deny to warn".to_owned()
            ),
            (
                "level-lowered".to_owned(),
                "test.params".to_owned(),
                "`test.params` lowered from deny to warn".to_owned()
            ),
        ]
    );
}

fn exception(path: &str) -> String {
    format!(
        "schema-version = 1\n\n[[exceptions]]\nrule = \"test.pass\"\npath = \"{path}\"\n\
         reason = \"later\"\n"
    )
}

// DES-0002 T-005: an added exception, and `crates/a/**` widened to `crates/**`.
#[test]
fn new_exceptions_are_reported() {
    let fixture = Fixture::repo(Some("schema-version = 1\n"));
    fixture.write_config(&exception("crates/a/**"));
    let document = fixture.policy_diff_json(&rules::all(), "main", 1);
    assert_eq!(
        messages(&document),
        ["new exception for `test.pass` on `crates/a/**`: \"later\""]
    );

    let fixture = Fixture::repo(Some(&exception("crates/a/**")));
    fixture.write_config(&exception("crates/**"));
    let document = fixture.policy_diff_json(&rules::all(), "main", 1);
    assert_eq!(
        messages(&document),
        ["new exception for `test.pass` on `crates/**`: \"later\""]
    );
}

fn limit(value: u32) -> String {
    config(&[&format!(
        "\"test.params\" = {{ level = \"warn\", limit = {value} }}"
    )])
}

// DES-0002 T-006: `limit` from 500 to 800, then to 200; one change each time.
#[test]
fn changed_parameters_are_reported() {
    let fixture = Fixture::repo(Some(&limit(500)));
    for value in [800, 200] {
        fixture.write_config(&limit(value));
        let document = fixture.policy_diff_json(&rules::all(), "main", 1);
        assert_eq!(
            changes(&document),
            [(
                "parameter-changed".to_owned(),
                "test.params".to_owned(),
                format!("`test.params` parameter `limit` changed from 500 to {value}")
            )]
        );
    }
}

// DES-0002 T-007: a raised level, a removed exception, a changed reason, reordered keys
// and table form are not weaker.
#[test]
fn stronger_and_equivalent_changes_pass() {
    let base = "schema-version = 1\n\n[rules]\n\"test.params\" = \"warn\"\n\
                \"test.pass\" = \"deny\"\n\n\
                [[exceptions]]\nrule = \"test.pass\"\npath = \"a/**\"\nreason = \"one\"\n\n\
                [[exceptions]]\nrule = \"test.pass\"\npath = \"b/**\"\nreason = \"two\"\n";
    let fixture = Fixture::repo(Some(base));
    fixture.write_config(
        "schema-version = 1\n# Reordered.\n[rules]\n\"test.pass\" = { level = \"deny\" }\n\
         \"test.params\" = { level = \"deny\" }\n\n\
         [[exceptions]]\nreason = \"a new reason\"\npath = \"b/**\"\nrule = \"test.pass\"\n",
    );
    let document = fixture.policy_diff_json(&rules::all(), "main", 0);
    assert_eq!(document["status"], "passed");
    assert_eq!(document["changes"], json!([]));
}

// DES-0002 T-008: a lowered level on line 6, and an entry removed from base line 9,
// which is marked `(base)` and listed last.
#[test]
fn changes_give_their_line_and_base_lines_come_last() {
    let fixture = Fixture::repo(Some(
        "schema-version = 1\n\n[rules]\n\"test.note\" = \"deny\"\n\n\"test.pass\" = \"deny\"\n\n\n\
         \"test.params\" = \"deny\"\n",
    ));
    fixture.write_config(
        "schema-version = 1\n\n[rules]\n\"test.note\" = \"deny\"\n\n\"test.pass\" = \"warn\"\n",
    );
    let document = fixture.policy_diff_json(&rules::all(), "main", 1);
    let locations: Vec<&Value> = document["changes"]
        .as_array()
        .expect("changes")
        .iter()
        .map(|change| &change["location"])
        .collect();
    assert_eq!(
        locations,
        [
            &json!({ "file": "foundry.toml", "line": 6, "base": false }),
            &json!({ "file": "foundry.toml", "line": 9, "base": true }),
        ]
    );

    let human = fixture
        .run(&rules::all(), &["policy-diff", "--base", "main"])
        .expect_code(1)
        .stdout;
    assert_eq!(
        human,
        "WEAKER  `test.pass` lowered from deny to warn\n  --> foundry.toml:6\n\
         WEAKER  `test.params` lowered from deny to warn\n  --> foundry.toml:9 (base)\n\n\
         Result: WEAKER. 2 changes. Undo them and fix the code, or ask a maintainer to \
         approve them.\n"
    );
}

// DES-0002 T-009: exit 1 and `weaker` with a weaker config, exit 0 and `passed` without.
#[test]
fn exit_codes_follow_the_result() {
    let fixture = Fixture::repo(Some(&config(&["\"test.pass\" = \"deny\""])));
    let passed = fixture.policy_diff_json(&rules::all(), "main", 0);
    assert_eq!(passed["status"], "passed");
    fixture.write_config(&config(&["\"test.pass\" = \"warn\""]));
    let weaker = fixture.policy_diff_json(&rules::all(), "main", 1);
    assert_eq!(weaker["status"], "weaker");

    // The built binary has no rules, so nothing can be weaker.
    Fixture::repo(Some("schema-version = 1\n"))
        .binary(&["policy-diff", "--base", "main"])
        .assert()
        .code(0)
        .stdout("Result: PASSED. Nothing is weaker than the base.\n");
}

// DES-0002 T-010: no workspace, and an invalid current config, exit 2; the config error
// is the same as `check` gives.
#[test]
fn no_workspace_or_an_invalid_config_exits_2() {
    let fixture = Fixture::repo(Some("schema-version = 1\n"));
    let env = Env {
        current_dir: Some(fixture.path("elsewhere")),
        ..fixture.env()
    };
    let args = ["policy-diff", "--base", "main", "--format", "json"];
    let document = run(&rules::all(), &Default::default(), &env, &args)
        .expect_code(2)
        .json();
    let error = single_error(&document);
    assert_eq!(error["message"], "no Cargo workspace found");
    assert_eq!(
        error["help"],
        "run `cargo foundry policy-diff` inside a Cargo workspace, or pass `--manifest-path`"
    );

    fixture.write_config(&config(&["\"test.nope\" = \"deny\""]));
    let document = fixture.policy_diff_json(&rules::all(), "main", 2);
    assert_eq!(document["status"], "error");
    let check = fixture.check_json(&rules::all(), 2);
    assert_eq!(document["errors"], check["errors"]);
    assert_eq!(
        document["errors"][0]["message"],
        "unknown rule ID `test.nope`"
    );
}

/// Asserts that a run is an error with help, and returns its message.
fn git_error(run: Run) -> String {
    let document = run.expect_code(2).json();
    let error = single_error(&document);
    assert_eq!(
        (&error["file"], &error["line"], &error["key"]),
        (&Value::Null, &Value::Null, &Value::Null)
    );
    assert!(error["help"].as_str().is_some_and(|help| !help.is_empty()));
    error["message"].as_str().expect("message").to_owned()
}

/// `assert_cmd` output as a [`Run`].
fn binary_run(cmd: &mut assert_cmd::Command) -> Run {
    let output = cmd.output().expect("run the binary");
    Run {
        code: u8::try_from(output.status.code().expect("exit code")).expect("small code"),
        stdout: String::from_utf8(output.stdout).expect("UTF-8 stdout"),
        stderr: String::from_utf8(output.stderr).expect("UTF-8 stderr"),
    }
}

const FETCH_HELP: &str = "fetch the base branch; in CI use `fetch-depth: 0`";

// DES-0002 T-011: no git on `PATH`, no repository, an unknown `REV`, a shallow clone and
// unrelated histories each exit 2 with help.
#[test]
fn git_problems_exit_2_with_help() {
    let args = ["policy-diff", "--base", "main", "--format", "json"];

    let fixture = Fixture::repo(Some("schema-version = 1\n"));
    let no_git = git_error(binary_run(
        fixture.binary(&args).env("PATH", fixture.path("elsewhere")),
    ));
    assert!(no_git.starts_with("could not run `git`"), "{no_git}");
    let document = binary_run(fixture.binary(&args).env("PATH", fixture.path("elsewhere")))
        .expect_code(2)
        .json();
    assert_eq!(single_error(&document)["help"], FETCH_HELP);

    let plain = Fixture::with_config("schema-version = 1\n");
    let mut cmd = plain.binary(&args);
    cmd.env("GIT_CEILING_DIRECTORIES", plain.path(""));
    assert_eq!(git_error(binary_run(&mut cmd)), "no git repository found");

    let nope = fixture.run(
        &rules::all(),
        &["policy-diff", "--base", "nope", "--format", "json"],
    );
    let document = nope.clone().expect_code(2).json();
    assert_eq!(single_error(&document)["help"], FETCH_HELP);
    assert_eq!(git_error(nope), "git cannot find `nope` or `HEAD`");
    let option = fixture.run(
        &rules::all(),
        &["policy-diff", "--base=--all", "--format", "json"],
    );
    assert_eq!(git_error(option), "git cannot find the revision `--all`");

    // A shallow clone that has the tips of `main` and `feature` but not the commit they
    // share.
    fixture.git(&["checkout", "-q", "-b", "feature"]);
    fixture.commit("on feature");
    fixture.git(&["checkout", "-q", "main"]);
    fixture.commit("on main");
    let url = format!("file://{}", fixture.root().display());
    let clone = fixture.path("clone");
    git_in(
        &fixture.path(""),
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            "--no-single-branch",
            "--branch",
            "feature",
            &url,
            clone.to_str().expect("UTF-8 path"),
        ],
    );
    let env = Env {
        current_dir: Some(clone),
        ..fixture.env()
    };
    let shallow = run(
        &rules::all(),
        &Default::default(),
        &env,
        &["policy-diff", "--base", "origin/main", "--format", "json"],
    );
    let document = shallow.clone().expect_code(2).json();
    assert_eq!(single_error(&document)["help"], FETCH_HELP);
    assert_eq!(
        git_error(shallow),
        "`origin/main` and `HEAD` have no merge base"
    );

    fixture.git(&["checkout", "-q", "--orphan", "other"]);
    fixture.commit("unrelated");
    fixture.git(&["checkout", "-q", "main"]);
    let unrelated = fixture.run(
        &rules::all(),
        &["policy-diff", "--base", "other", "--format", "json"],
    );
    assert_eq!(
        git_error(unrelated),
        "`other` and `HEAD` have no merge base"
    );
}

// DES-0002 T-012: a base file that is bad TOML counts as the default config; a base
// entry for an unknown rule is skipped. One note each, and the status is unchanged.
#[test]
fn an_old_base_gives_notes() {
    let fixture = Fixture::repo(Some("schema-version = 1\n[rules\n"));
    // Lower than the default, so the change shows that the default config is the base.
    fixture.write_config(&config(&["\"test.pass\" = \"allow\""]));
    let document = fixture.policy_diff_json(&rules::all(), "main", 1);
    assert_eq!(
        messages(&document),
        ["`test.pass` lowered from deny to allow"]
    );
    let notes = document["notes"].as_array().expect("notes");
    assert_eq!(notes.len(), 1, "{document:#}");
    let note = notes[0].as_str().expect("note");
    assert!(
        note.starts_with("the base `foundry.toml` is not valid for this version of Foundry")
            && note.ends_with("so the default config is used as the base"),
        "{note}"
    );

    let fixture = Fixture::repo(Some(&config(&[
        "\"test.gone\" = \"deny\"",
        "\"test.pass\" = \"deny\"",
    ])));
    fixture.write_config(&config(&["\"test.pass\" = \"warn\""]));
    let document = fixture.policy_diff_json(&rules::all(), "main", 1);
    assert_eq!(
        document["notes"],
        json!([
            "the base `foundry.toml` names unknown rule ID `test.gone` on line 4; that entry is \
             skipped"
        ])
    );
    assert_eq!(
        messages(&document),
        ["`test.pass` lowered from deny to warn"]
    );
}

/// The field names of a JSON object, sorted.
fn keys(value: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = value
        .as_object()
        .unwrap_or_else(|| panic!("not an object: {value}"))
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    keys
}

/// A repository whose working copy is weaker than `main` in all three ways, and whose
/// base names an unknown rule, so every JSON field has a value.
pub fn weaker_fixture() -> Fixture {
    let fixture = Fixture::repo(Some(&config(&[
        "\"test.gone\" = \"deny\"",
        "\"test.pass\" = \"deny\"",
    ])));
    fixture.write_config(
        "schema-version = 1\n\n[rules]\n\"test.pass\" = \"warn\"\n\
         \"test.params\" = { level = \"warn\", limit = 800 }\n\n\
         [[exceptions]]\nrule = \"test.pass\"\npath = \"crates/**\"\nreason = \"later\"\n",
    );
    fixture
}

/// Passed, weaker and error runs of `policy-diff --format json`.
pub fn json_documents() -> [Value; 3] {
    let passed = Fixture::repo(Some("schema-version = 1\n"));
    let error = Fixture::repo(Some("schema-version = 1\n"));
    error.write_config("schema-version = 1\ncolor = 1\n");
    [
        passed.policy_diff_json(&rules::all(), "main", 0),
        weaker_fixture().policy_diff_json(&rules::all(), "main", 1),
        error.policy_diff_json(&rules::all(), "main", 2),
    ]
}

/// `policy-diff` in human and JSON form with `env`.
fn outputs(fixture: &Fixture, env: &Env) -> [String; 2] {
    let human = ["policy-diff", "--base", "main"];
    let json = ["policy-diff", "--base", "main", "--format", "json"];
    [&human[..], &json].map(|args| {
        let run = run(&rules::all(), &Default::default(), env, args).expect_code(1);
        assert!(!run.stdout.contains(fixture.root().to_str().expect("UTF-8")));
        run.stdout
    })
}

// DES-0002 T-013: passed, weaker and error runs print one document with every field;
// runs from another path, and with or without `NO_COLOR`, give the same bytes, without
// color (R-011).
#[test]
fn json_documents_have_every_field_and_output_is_the_same_everywhere() {
    let [passed, weaker, error] = json_documents();
    let top = ["changes", "errors", "notes", "schema-version", "status"];
    for (document, status) in [(&passed, "passed"), (&weaker, "weaker"), (&error, "error")] {
        assert_eq!(keys(document), top, "{document:#}");
        assert_eq!(document["status"], status);
    }
    assert_eq!(passed["changes"], json!([]));
    let kinds: Vec<&str> = weaker["changes"]
        .as_array()
        .expect("changes")
        .iter()
        .map(|change| {
            assert_eq!(keys(change), ["kind", "location", "message", "rule"]);
            assert_eq!(keys(&change["location"]), ["base", "file", "line"]);
            change["kind"].as_str().expect("kind")
        })
        .collect();
    assert_eq!(
        kinds,
        ["level-lowered", "parameter-changed", "exception-added"]
    );
    assert!(weaker["notes"][0].is_string());
    assert_eq!(
        keys(&error["errors"][0]),
        ["column", "file", "help", "key", "line", "message"]
    );

    let first = weaker_fixture();
    let second = weaker_fixture();
    let expected = outputs(&first, &first.env());
    assert!(!expected[0].contains('\x1b'), "{}", expected[0]);
    assert_eq!(outputs(&first, &first.env()), expected);
    assert_eq!(outputs(&second, &second.env()), expected);
    let no_color = Env {
        no_color: Some("1".into()),
        stdout_is_terminal: true,
        ..first.env()
    };
    assert_eq!(outputs(&first, &no_color), expected);
    let terminal = Env {
        stdout_is_terminal: true,
        ..first.env()
    };
    let [human, json] = outputs(&first, &terminal);
    assert!(human.contains("\x1b["), "{human}");
    assert_eq!(json, expected[1]);
}

/// The path of the real `git` on `PATH`.
fn real_git() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|dir| dir.join("git"))
        .find(|git| git.is_file())
        .expect("git on PATH")
}

/// Every file under `dir` with its contents, including the `.git` folder.
fn snapshot(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in fs::read_dir(dir).expect("read directory") {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            snapshot(&path, out);
        } else {
            let contents = fs::read(&path).expect("read file");
            out.insert(path, contents);
        }
    }
}

// DES-0002 T-014: a fake `git` logs its calls. Only `merge-base` and `show` run, and
// refs, the index and files do not change (R-012). The base has no `foundry.toml`, so
// both ways of reading it run; the work tree and the index have uncommitted changes.
#[test]
fn only_merge_base_and_show_run_and_nothing_changes() {
    let fixture = Fixture::repo(None);
    fixture.git(&["checkout", "-q", "-b", "feature"]);
    fixture.write_config("schema-version = 1\n");
    fixture.commit("add foundry.toml");
    fixture.write_config("schema-version = 1\n# uncommitted\n");
    fixture.write("ws/crates/app/src/lib.rs", "// staged\n");
    fixture.git(&["add", "crates/app/src/lib.rs"]);

    let log = fixture.path("git.log");
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$1\" >> '{log}'\nexec '{real}' \"$@\"\n",
        log = log.display(),
        real = real_git().display(),
    );
    fixture.write("git-bin/git", &script);
    fs::set_permissions(
        fixture.path("git-bin/git"),
        fs::Permissions::from_mode(0o755),
    )
    .expect("make the fake git executable");
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs = std::iter::once(fixture.path("git-bin")).chain(std::env::split_paths(&path));
    let path = std::env::join_paths(dirs).expect("valid PATH");

    let mut before = BTreeMap::new();
    snapshot(&fixture.root(), &mut before);
    for format in ["human", "json"] {
        fixture
            .binary(&["policy-diff", "--base", "main", "--format", format])
            .env("PATH", &path)
            .assert()
            .code(0);
    }
    let mut after = BTreeMap::new();
    snapshot(&fixture.root(), &mut after);
    assert!(before == after, "the repository or its files changed");

    let calls = fs::read_to_string(&log).expect("git log");
    let calls: Vec<&str> = calls.lines().collect();
    assert_eq!(calls, ["merge-base", "show", "show"].repeat(2));
}

// DES-0002 R-012: in a partial clone that lacks the base `foundry.toml`, git does not
// fetch it, and the comparison does not run.
#[test]
fn a_partial_clone_fetches_nothing() {
    let fixture = Fixture::repo(Some(&config(&["\"test.pass\" = \"deny\""])));
    fixture.git(&["config", "uploadpack.allowFilter", "true"]);
    fixture.write_config(&config(&["\"test.pass\" = \"warn\""]));
    fixture.commit("lower");
    let url = format!("file://{}", fixture.root().display());
    let clone = fixture.path("clone");
    let clone_path = clone.to_str().expect("UTF-8 path");
    git_in(
        &fixture.path(""),
        &["clone", "-q", "--filter=blob:none", &url, clone_path],
    );
    let missing = || {
        git_in(
            &clone,
            &["rev-list", "--objects", "--missing=print", "--all"],
        )
    };
    let before = missing();
    assert!(before.lines().any(|line| line.starts_with('?')), "{before}");

    let env = Env {
        current_dir: Some(clone.clone()),
        ..fixture.env()
    };
    let run = run(
        &rules::all(),
        &Default::default(),
        &env,
        &["policy-diff", "--base", "HEAD~1", "--format", "json"],
    );
    let document = run.expect_code(2).json();
    let error = single_error(&document);
    assert_eq!(
        error["message"],
        "the base `foundry.toml` is not in the local repository"
    );
    assert_eq!(error["help"], FETCH_HELP);
    assert_eq!(missing(), before, "an object was fetched");
}

// DES-0002 R-002: git finds the repository from the workspace root, even when the
// caller set `GIT_DIR` or `GIT_WORK_TREE`, as in a git hook.
#[test]
fn git_variables_of_the_caller_are_ignored() {
    // The built binary has no rules; with the caller's `GIT_DIR`, git would find no
    // repository and the run would exit 2.
    let fixture = Fixture::repo(Some("schema-version = 1\n"));
    fixture
        .binary(&["policy-diff", "--base", "main"])
        .env("GIT_DIR", fixture.path("nowhere"))
        .env("GIT_WORK_TREE", fixture.path("nowhere"))
        .assert()
        .code(0);
}

// DES-0002 R-002, R-003: when `foundry.toml` is a symbolic link, the base is the file it
// points to at the merge base, as on disk, so a lowered level there is reported.
#[test]
fn a_symbolic_link_at_the_base_is_followed() {
    let fixture = Fixture::repo(None);
    fixture.write(
        "ws/policy/foundry.toml",
        &config(&["\"test.pass\" = \"deny\""]),
    );
    std::os::unix::fs::symlink("policy/foundry.toml", fixture.path("ws/foundry.toml"))
        .expect("make the link");
    fixture.commit("link");
    fixture.write(
        "ws/policy/foundry.toml",
        &config(&["\"test.pass\" = \"warn\""]),
    );
    let document = fixture.policy_diff_json(&rules::all(), "main", 1);
    assert_eq!(document["notes"], json!([]));
    assert_eq!(
        messages(&document),
        ["`test.pass` lowered from deny to warn"]
    );
}

// DES-0002 R-012: the user's git config cannot change how the base is read, for
// example colored `git show` output.
#[test]
fn colored_git_output_is_turned_off() {
    let fixture = Fixture::repo(None);
    fixture.write("ws/foundry.toml/file", "x\n");
    fixture.commit("folder");
    fixture.git(&["config", "color.ui", "always"]);
    fixture.git(&["rm", "-q", "-r", "foundry.toml"]);
    fixture.write_config(&config(&[]));
    let document = fixture.policy_diff_json(&rules::all(), "main", 0);
    assert_eq!(
        document["notes"],
        json!([
            "cannot read the base `foundry.toml` (it is a folder), so the default config is \
             used as the base"
        ])
    );
}

// DES-0002 R-010: a folder named `foundry.toml` at the base cannot be read, so the base
// is the default config, with a note that says why.
#[test]
fn a_folder_at_the_base_is_unreadable() {
    let fixture = Fixture::repo(None);
    fixture.write("ws/foundry.toml/file", "x\n");
    fixture.commit("folder");
    fixture.git(&["rm", "-q", "-r", "foundry.toml"]);
    fixture.write_config(&config(&["\"test.pass\" = \"allow\""]));
    let document = fixture.policy_diff_json(&rules::all(), "main", 1);
    assert_eq!(
        document["notes"],
        json!([
            "cannot read the base `foundry.toml` (it is a folder), so the default config is \
             used as the base"
        ])
    );
    assert_eq!(
        messages(&document),
        ["`test.pass` lowered from deny to allow"]
    );
}
