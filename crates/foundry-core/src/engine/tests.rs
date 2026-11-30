//! Engine tests with test-only rules (DES-0001 section 5, "Engine tests").

use super::*;
use crate::config::Config;
use crate::rule::{Level, Location, ParamSpec, RuleDoc};

type RunFn = fn() -> Result<RuleOutcome, RuleError>;

/// A test-only rule whose `run` is a plain function.
struct Fake {
    id: &'static str,
    default_level: Level,
    accepts_exceptions: bool,
    notice: Option<&'static str>,
    run: RunFn,
}

const fn fake(id: &'static str, run: RunFn) -> Fake {
    Fake {
        id,
        default_level: Level::Deny,
        accepts_exceptions: true,
        notice: None,
        run,
    }
}

static DOC: RuleDoc = RuleDoc {
    summary: "test rule",
    purpose: "test rule",
    sections: &[],
    fix: "test rule",
    limits: "test rule",
    example: "",
};

impl Rule for Fake {
    fn id(&self) -> RuleId {
        RuleId::new(self.id)
    }

    fn default_level(&self) -> Level {
        self.default_level
    }

    fn params(&self) -> &'static [ParamSpec] {
        &[]
    }

    fn has_locations(&self) -> bool {
        true
    }

    fn accepts_exceptions(&self) -> bool {
        self.accepts_exceptions
    }

    fn disabled_notice(&self) -> Option<&'static str> {
        self.notice
    }

    fn doc(&self) -> &'static RuleDoc {
        &DOC
    }

    fn run(&self, _ctx: &CheckContext) -> Result<RuleOutcome, RuleError> {
        (self.run)()
    }
}

fn passes() -> Result<RuleOutcome, RuleError> {
    Ok(RuleOutcome::default())
}

fn finds(findings: Vec<Finding>) -> Result<RuleOutcome, RuleError> {
    Ok(RuleOutcome {
        findings,
        ..RuleOutcome::default()
    })
}

fn fails(reason: &str, help: Option<&str>) -> Result<RuleOutcome, RuleError> {
    Err(RuleError {
        reason: reason.to_owned(),
        help: help.map(str::to_owned),
    })
}

fn finding(message: &str, file: &str, line: u32) -> Finding {
    Finding {
        message: message.to_owned(),
        location: Some(Location {
            file: file.to_owned(),
            line: Some(line),
        }),
        help: None,
        output: None,
    }
}

/// One active finding in `crates/legacy/Cargo.toml`.
fn finds_legacy() -> Result<RuleOutcome, RuleError> {
    finds(vec![finding("legacy", "crates/legacy/Cargo.toml", 9)])
}

fn config(registry: &'static [&'static dyn Rule], body: &str) -> Config {
    Config::parse_with(&format!("schema-version = 1\n{body}"), registry)
        .unwrap_or_else(|errors| panic!("invalid test config: {errors:#?}"))
}

fn run_skipping(
    registry: &'static [&'static dyn Rule],
    body: &str,
    skip: &[&'static str],
) -> Report {
    let options = CheckOptions {
        skip: skip.iter().copied().map(RuleId::new).collect(),
    };
    check(
        &config(registry, body),
        &CheckContext::new("/workspace", "cargo"),
        &options,
    )
}

fn run(registry: &'static [&'static dyn Rule], body: &str) -> Report {
    run_skipping(registry, body, &[])
}

fn result<'r>(report: &'r Report, id: &str) -> &'r RuleResult {
    report
        .results()
        .iter()
        .find(|result| result.rule().as_str() == id)
        .unwrap_or_else(|| panic!("no result for {id}"))
}

fn ids(results: &[RuleResult]) -> Vec<&'static str> {
    results
        .iter()
        .map(|result| result.rule().as_str())
        .collect()
}

// DES-0001 T-019: R-030, R-031, R-032. Also R-058: results are in rule-ID order.
#[test]
fn one_result_per_enabled_rule_and_disabled_rules_listed() {
    static A: Fake = fake("t.a", passes);
    static B: Fake = fake("t.b", passes);
    static C: Fake = fake("t.c", passes);
    static D: Fake = fake("t.d", passes);
    static E: Fake = fake("t.e", passes);
    static RULES: [&dyn Rule; 5] = [&A, &B, &C, &D, &E];
    let report = run(
        &RULES,
        r#"
[rules]
"t.e" = "allow"
"t.c" = "warn"
"t.b" = "allow"
"t.a" = "deny"
"t.d" = "deny"
"#,
    );
    assert_eq!(ids(report.results()), ["t.a", "t.c", "t.d"]);
    assert_eq!(result(&report, "t.c").level(), EnabledLevel::Warn);
    assert_eq!(result(&report, "t.d").level(), EnabledLevel::Deny);
    let disabled: Vec<&str> = report.disabled().iter().map(|id| id.as_str()).collect();
    assert_eq!(disabled, ["t.b", "t.e"]);
    assert!(report.disabled_notes().is_empty());
}

// DES-0001 R-058: rules run one at a time, in ascending rule-ID order.
#[test]
fn rules_run_in_rule_id_order() {
    use std::sync::Mutex;
    static ORDER: Mutex<Vec<&str>> = Mutex::new(Vec::new());
    fn record(id: &'static str) -> Result<RuleOutcome, RuleError> {
        ORDER
            .lock()
            .map_err(|_| RuleError {
                reason: "poisoned".to_owned(),
                help: None,
            })?
            .push(id);
        passes()
    }
    static CLIPPY: Fake = fake("tool.clippy", || record("tool.clippy"));
    static FMT: Fake = fake("tool.fmt", || record("tool.fmt"));
    static TEST: Fake = fake("tool.test", || record("tool.test"));
    static RULES: [&dyn Rule; 3] = [&CLIPPY, &FMT, &TEST];
    let report = run(&RULES, "");
    assert_eq!(
        ids(report.results()),
        ["tool.clippy", "tool.fmt", "tool.test"]
    );
    assert_eq!(
        *ORDER.lock().expect("lock"),
        ["tool.clippy", "tool.fmt", "tool.test"]
    );
}

// DES-0001 T-020 at library level: R-033, R-034, R-047.
#[test]
fn rule_error_is_an_error_result_that_fails_a_deny_rule() {
    static A: Fake = fake("t.a", || fails("cannot resolve base", Some("fetch it")));
    static RULES: [&dyn Rule; 1] = [&A];
    let report = run(&RULES, "");
    let a = result(&report, "t.a");
    assert_eq!(a.status(), Status::Error);
    assert_eq!(
        a.error().map(|e| e.reason.as_str()),
        Some("cannot resolve base")
    );
    assert!(a.diagnostics().is_empty());
    assert_eq!(report.status(), OverallStatus::Failed);
    assert_eq!(report.exit_code(), 1);
}

// DES-0001 T-021: R-033, R-034.
#[test]
fn panicking_rules_are_errors() {
    static STRING: Fake = fake("t.a", || panic!("boom {}", 42));
    static STR: Fake = fake("t.b", || panic!("static boom"));
    static OTHER: Fake = fake("t.c", || std::panic::panic_any(7_u32));
    static AFTER: Fake = fake("t.d", passes);
    static RULES: [&dyn Rule; 4] = [&STRING, &STR, &OTHER, &AFTER];
    let report = run(&RULES, "");
    let reasons: Vec<(Status, Option<&str>, Option<&str>)> = report
        .results()
        .iter()
        .map(|r| {
            let error = r.error();
            (
                r.status(),
                error.map(|e| e.reason.as_str()),
                error.and_then(|e| e.help.as_deref()),
            )
        })
        .collect();
    assert_eq!(
        reasons,
        [
            (Status::Error, Some("rule panicked: boom 42"), None),
            (Status::Error, Some("rule panicked: static boom"), None),
            (Status::Error, Some("rule panicked"), None),
            (Status::Passed, None, None),
        ]
    );
    assert_eq!(report.status(), OverallStatus::Failed);
    assert_eq!(report.exit_code(), 1);
}

// DES-0001 R-034: an error always has a non-empty reason.
#[test]
fn error_without_a_reason_gets_one() {
    static A: Fake = fake("t.a", || fails("  ", Some("h")));
    static RULES: [&dyn Rule; 1] = [&A];
    let report = run(&RULES, "");
    let error = result(&report, "t.a").error().expect("error");
    assert_eq!(error.reason, "rule returned an error without a reason");
    assert_eq!(error.help.as_deref(), Some("h"));
}

// DES-0001 T-022: R-035, R-036.
#[test]
fn skipped_rule_is_not_run_and_the_run_is_incomplete() {
    static A: Fake = fake("t.a", passes);
    static B: Fake = fake("t.b", || panic!("must not be started"));
    static RULES: [&dyn Rule; 2] = [&A, &B];
    let report = run_skipping(&RULES, "", &["t.b"]);
    let b = result(&report, "t.b");
    assert_eq!(b.status(), Status::NotRun);
    assert!(b.error().is_none() && b.diagnostics().is_empty() && b.notes().is_empty());
    assert_eq!(
        report.summary(),
        Summary {
            passed: 1,
            not_run: 1,
            ..Summary::default()
        }
    );
    assert_eq!(report.status(), OverallStatus::Incomplete);
    assert_eq!(report.exit_code(), 0);
}

// DES-0001 section 3.2.3: a deny failure wins over not-run; skipping a disabled rule
// gives no result (R-031).
#[test]
fn deny_failure_wins_over_not_run() {
    static A: Fake = fake("t.a", finds_legacy);
    static B: Fake = fake("t.b", passes);
    static C: Fake = fake("t.c", passes);
    static RULES: [&dyn Rule; 3] = [&A, &B, &C];
    let report = run_skipping(&RULES, "[rules]\n\"t.c\" = \"allow\"\n", &["t.b", "t.c"]);
    assert_eq!(ids(report.results()), ["t.a", "t.b"]);
    assert_eq!(report.status(), OverallStatus::Failed);
    assert_eq!(report.exit_code(), 1);
}

// DES-0001 T-023 at library level: R-038, R-039, R-040.
#[test]
fn diagnostics_carry_rule_level_message_and_location() {
    static A: Fake = fake("t.a", || {
        finds(vec![Finding {
            message: "crate `my-domain` depends on `my-infra`".to_owned(),
            location: Some(Location {
                file: "crates/domain/Cargo.toml".to_owned(),
                line: Some(14),
            }),
            help: Some("remove the dependency".to_owned()),
            output: Some("tool text".to_owned()),
        }])
    });
    static RULES: [&dyn Rule; 1] = [&A];
    let report = run(&RULES, "[rules]\n\"t.a\" = \"warn\"\n");
    assert_eq!(
        result(&report, "t.a").diagnostics(),
        [Diagnostic {
            rule: RuleId::new("t.a"),
            level: EnabledLevel::Warn,
            message: "crate `my-domain` depends on `my-infra`".to_owned(),
            location: Some(Location {
                file: "crates/domain/Cargo.toml".to_owned(),
                line: Some(14),
            }),
            help: Some("remove the dependency".to_owned()),
            output: Some("tool text".to_owned()),
            excepted: None,
        }]
    );
}

// DES-0001 T-024 at library level: R-041, R-042, R-044, R-048.
#[test]
fn excepted_diagnostic_stays_and_the_rule_passes() {
    static A: Fake = fake("t.a", finds_legacy);
    static RULES: [&dyn Rule; 1] = [&A];
    let report = run(
        &RULES,
        r#"
[[exceptions]]
rule = "t.a"
path = "crates/legacy/**"
reason = "Migration tracked in #12"
"#,
    );
    let a = result(&report, "t.a");
    assert_eq!(a.status(), Status::Passed);
    assert_eq!(a.diagnostics().len(), 1);
    assert_eq!(
        a.diagnostics()[0].excepted,
        Some(Excepted {
            reason: "Migration tracked in #12".to_owned(),
            index: 0,
        })
    );
    assert!(report.unused_exceptions().is_empty());
    assert_eq!(report.status(), OverallStatus::Passed);
    assert_eq!(report.exit_code(), 0);
}

// DES-0001 T-024, T-026: R-044. One active diagnostic fails the rule even when another
// is excepted.
#[test]
fn rule_fails_when_any_diagnostic_is_active() {
    static A: Fake = fake("t.a", || {
        finds(vec![
            finding("excepted", "crates/legacy/Cargo.toml", 9),
            finding("active", "crates/domain/Cargo.toml", 14),
        ])
    });
    static RULES: [&dyn Rule; 1] = [&A];
    let report = run(
        &RULES,
        "[[exceptions]]\nrule = \"t.a\"\npath = \"crates/legacy/**\"\nreason = \"r\"\n",
    );
    let a = result(&report, "t.a");
    assert_eq!(a.status(), Status::Failed);
    let excepted: Vec<bool> = a
        .diagnostics()
        .iter()
        .map(|d| d.excepted.is_some())
        .collect();
    assert_eq!(excepted, [true, false]);
}

// DES-0001 T-025: R-043.
#[test]
fn finding_without_a_location_is_never_excepted() {
    static A: Fake = fake("t.a", || {
        finds(vec![Finding {
            message: "workspace-wide".to_owned(),
            location: None,
            help: None,
            output: None,
        }])
    });
    static RULES: [&dyn Rule; 1] = [&A];
    let report = run(
        &RULES,
        "[[exceptions]]\nrule = \"t.a\"\npath = \"**\"\nreason = \"everything\"\n",
    );
    let a = result(&report, "t.a");
    assert_eq!(a.diagnostics()[0].excepted, None);
    assert_eq!(a.status(), Status::Failed);
    assert_eq!(report.unused_exceptions().len(), 1);
}

// DES-0001 section 3.2.2: an exception applies only to diagnostics of its own rule.
#[test]
fn exception_applies_only_to_its_rule() {
    static A: Fake = fake("t.a", finds_legacy);
    static B: Fake = fake("t.b", passes);
    static RULES: [&dyn Rule; 2] = [&A, &B];
    let report = run(
        &RULES,
        "[[exceptions]]\nrule = \"t.b\"\npath = \"crates/**\"\nreason = \"r\"\n",
    );
    assert_eq!(result(&report, "t.a").status(), Status::Failed);
    assert_eq!(report.unused_exceptions()[0].rule, RuleId::new("t.b"));
}

// DES-0001 T-026 at library level: R-044, R-047.
#[test]
fn active_deny_diagnostic_fails_the_check() {
    static A: Fake = fake("t.a", finds_legacy);
    static RULES: [&dyn Rule; 1] = [&A];
    let report = run(&RULES, "");
    assert_eq!(result(&report, "t.a").status(), Status::Failed);
    assert_eq!(report.status(), OverallStatus::Failed);
    assert_eq!(report.exit_code(), 1);
    assert_eq!(
        report.summary(),
        Summary {
            failed: 1,
            ..Summary::default()
        }
    );
}

// DES-0001 T-027 at library level: R-045, R-046.
#[test]
fn unused_exceptions_are_listed_and_do_not_change_the_exit_code() {
    static A: Fake = fake("t.a", passes);
    static B: Fake = fake("t.b", finds_legacy);
    static RULES: [&dyn Rule; 2] = [&A, &B];
    let exceptions = r#"
[[exceptions]]
rule = "t.a"
path = "crates/nothing/**"
reason = "matches nothing"

[[exceptions]]
rule = "t.b"
path = "crates/**"
reason = "rule is disabled"
"#;
    let report = run(
        &RULES,
        &format!("[rules]\n\"t.b\" = \"allow\"\n{exceptions}"),
    );
    assert_eq!(
        report.unused_exceptions(),
        [
            UnusedException {
                index: 0,
                rule: RuleId::new("t.a"),
                path: "crates/nothing/**".to_owned(),
                reason: "matches nothing".to_owned(),
            },
            UnusedException {
                index: 1,
                rule: RuleId::new("t.b"),
                path: "crates/**".to_owned(),
                reason: "rule is disabled".to_owned(),
            },
        ]
    );
    let without = run(&RULES, "[rules]\n\"t.b\" = \"allow\"\n");
    assert_eq!(report.exit_code(), without.exit_code());
    assert_eq!(report.status(), OverallStatus::Passed);
}

// DES-0001 T-029 at library level: R-048, R-049, R-050.
#[test]
fn warn_failures_and_errors_are_reported_but_do_not_fail_the_check() {
    static A: Fake = fake("t.a", finds_legacy);
    static B: Fake = fake("t.b", || fails("no base", None));
    static RULES: [&dyn Rule; 2] = [&A, &B];
    let report = run(&RULES, "[rules]\n\"t.a\" = \"warn\"\n\"t.b\" = \"warn\"\n");
    let a = result(&report, "t.a");
    assert_eq!(a.status(), Status::Failed);
    assert_eq!(a.diagnostics()[0].message, "legacy");
    assert_eq!(a.diagnostics()[0].level, EnabledLevel::Warn);
    let b = result(&report, "t.b");
    assert_eq!(b.status(), Status::Error);
    assert_eq!(b.error().map(|e| e.reason.as_str()), Some("no base"));
    assert_eq!(report.status(), OverallStatus::Passed);
    assert_eq!(report.exit_code(), 0);
}

// DES-0001 T-035: R-037.
#[test]
fn notes_do_not_change_the_status() {
    static A: Fake = fake("t.a", || {
        Ok(RuleOutcome {
            notes: vec!["policy introduced; no base version to compare".to_owned()],
            ..RuleOutcome::default()
        })
    });
    static RULES: [&dyn Rule; 1] = [&A];
    let report = run(&RULES, "");
    let a = result(&report, "t.a");
    assert_eq!(a.status(), Status::Passed);
    assert_eq!(a.notes(), ["policy introduced; no base version to compare"]);
    assert_eq!(report.status(), OverallStatus::Passed);
    assert_eq!(report.exit_code(), 0);
}

// DES-0001 T-036: R-041.
#[test]
fn first_matching_exception_in_file_order_wins() {
    static A: Fake = fake("t.a", finds_legacy);
    static RULES: [&dyn Rule; 1] = [&A];
    let report = run(
        &RULES,
        r#"
[[exceptions]]
rule = "t.a"
path = "crates/legacy/*"
reason = "first"

[[exceptions]]
rule = "t.a"
path = "crates/**"
reason = "second"
"#,
    );
    let excepted = result(&report, "t.a").diagnostics()[0].excepted.clone();
    assert_eq!(
        excepted,
        Some(Excepted {
            reason: "first".to_owned(),
            index: 0,
        })
    );
    let unused: Vec<usize> = report.unused_exceptions().iter().map(|e| e.index).collect();
    assert_eq!(unused, [1]);
}

// DES-0001 T-040: R-034.
#[test]
fn error_help_is_kept_or_none() {
    static A: Fake = fake("t.a", || fails("r", Some("h")));
    static B: Fake = fake("t.b", || fails("r", None));
    static RULES: [&dyn Rule; 2] = [&A, &B];
    let report = run(&RULES, "");
    for (id, help) in [("t.a", Some("h")), ("t.b", None)] {
        let result = result(&report, id);
        assert_eq!(result.status(), Status::Error);
        assert!(result.diagnostics().is_empty());
        let error = result.error().expect("error");
        assert_eq!(error.reason, "r");
        assert_eq!(error.help.as_deref(), help, "{id}");
    }
}

// DES-0001 T-041: R-058.
#[test]
fn diagnostics_keep_the_rule_order() {
    static A: Fake = fake("t.a", || {
        finds(vec![
            finding("first", "b.toml", 2),
            finding("second", "a.toml", 9),
            finding("third", "a.toml", 1),
        ])
    });
    static RULES: [&dyn Rule; 1] = [&A];
    let report = run(&RULES, "");
    let order: Vec<(&str, Option<u32>)> = result(&report, "t.a")
        .diagnostics()
        .iter()
        .filter_map(|d| d.location.as_ref())
        .map(|location| (location.file.as_str(), location.line))
        .collect();
    assert_eq!(
        order,
        [
            ("b.toml", Some(2)),
            ("a.toml", Some(9)),
            ("a.toml", Some(1))
        ]
    );
}

fn overriding(level: Option<EnabledLevel>) -> Result<RuleOutcome, RuleError> {
    Ok(RuleOutcome {
        findings: vec![finding("weakened", "foundry.toml", 6)],
        notes: Vec::new(),
        level_override: level,
    })
}

// DES-0001 T-042: R-062.
#[test]
fn level_override_can_only_raise_the_level() {
    static RAISE: Fake = fake("t.a", || overriding(Some(EnabledLevel::Deny)));
    static LOWER: Fake = fake("t.b", || overriding(Some(EnabledLevel::Warn)));
    static RULES: [&dyn Rule; 2] = [&RAISE, &LOWER];
    let report = run(&RULES, "[rules]\n\"t.a\" = \"warn\"\n\"t.b\" = \"allow\"\n");
    let a = result(&report, "t.a");
    assert_eq!(a.level(), EnabledLevel::Deny);
    assert_eq!(a.diagnostics()[0].level, EnabledLevel::Deny);
    assert_eq!(report.status(), OverallStatus::Failed);
    assert_eq!(report.exit_code(), 1);

    let report = run(&RULES, "[rules]\n\"t.a\" = \"allow\"\n\"t.b\" = \"deny\"\n");
    let b = result(&report, "t.b");
    assert_eq!(b.level(), EnabledLevel::Deny);
    assert_eq!(b.diagnostics()[0].level, EnabledLevel::Deny);
}

// DES-0001 T-042: without an override, a warn rule stays at warn.
#[test]
fn no_override_keeps_the_resolved_level() {
    static A: Fake = fake("t.a", || overriding(None));
    static RULES: [&dyn Rule; 1] = [&A];
    let report = run(&RULES, "[rules]\n\"t.a\" = \"warn\"\n");
    let a = result(&report, "t.a");
    assert_eq!(a.level(), EnabledLevel::Warn);
    assert_eq!(a.diagnostics()[0].level, EnabledLevel::Warn);
    assert_eq!(report.exit_code(), 0);
}

// DES-0001 T-043 at library level: R-063.
#[test]
fn exception_for_a_rule_that_rejects_exceptions_is_a_config_error() {
    static A: Fake = Fake {
        accepts_exceptions: false,
        ..fake("t.a", passes)
    };
    static RULES: [&dyn Rule; 1] = [&A];
    for level in ["deny", "allow"] {
        let source = format!(
            "schema-version = 1\n[rules]\n\"t.a\" = \"{level}\"\n\
             [[exceptions]]\nrule = \"t.a\"\npath = \"**\"\nreason = \"r\"\n"
        );
        let errors = Config::parse_with(&source, &RULES).expect_err("config error");
        let keys: Vec<Option<&str>> = errors.iter().map(|e| e.key.as_deref()).collect();
        assert_eq!(keys, [Some("exceptions[0].rule")], "{level}");
    }
}

// DES-0001 T-044: R-064.
#[test]
fn disabled_notices_are_listed_in_rule_id_order() {
    static A: Fake = Fake {
        notice: Some("x is disabled"),
        ..fake("t.a", passes)
    };
    static B: Fake = fake("t.b", passes);
    static C: Fake = Fake {
        notice: Some("c is disabled"),
        ..fake("t.c", passes)
    };
    static RULES: [&dyn Rule; 3] = [&A, &B, &C];
    let report = run(
        &RULES,
        "[rules]\n\"t.a\" = \"allow\"\n\"t.b\" = \"allow\"\n",
    );
    let disabled: Vec<&str> = report.disabled().iter().map(|id| id.as_str()).collect();
    assert_eq!(disabled, ["t.a", "t.b"]);
    assert_eq!(report.disabled_notes(), ["x is disabled"]);
}

// DES-0001 section 3.2.3: the overall status of a clean run.
#[test]
fn all_passing_rules_pass() {
    static A: Fake = fake("t.a", passes);
    static B: Fake = fake("t.b", passes);
    static RULES: [&dyn Rule; 2] = [&A, &B];
    let report = run(&RULES, "");
    assert_eq!(report.status(), OverallStatus::Passed);
    assert_eq!(report.exit_code(), 0);
    assert_eq!(
        report.summary(),
        Summary {
            passed: 2,
            ..Summary::default()
        }
    );
}

#[test]
fn statuses_are_written_as_in_reports() {
    let statuses = [
        Status::Passed,
        Status::Failed,
        Status::Error,
        Status::NotRun,
    ];
    let text: Vec<&str> = statuses.iter().map(|s| s.as_str()).collect();
    assert_eq!(text, ["passed", "failed", "error", "not-run"]);
    let overall = [
        OverallStatus::Passed,
        OverallStatus::Failed,
        OverallStatus::Incomplete,
    ];
    let text: Vec<(&str, u8)> = overall
        .iter()
        .map(|s| (s.as_str(), s.exit_code()))
        .collect();
    assert_eq!(text, [("passed", 0), ("failed", 1), ("incomplete", 0)]);
}
