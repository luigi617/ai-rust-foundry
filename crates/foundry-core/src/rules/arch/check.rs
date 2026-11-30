//! Matching declared dependencies against boundaries and building the diagnostics
//! (DES-0002 section 3.2). Everything here is a pure function of the config, the
//! metadata and the manifest text.

use std::path::Path;

use super::manifest::Manifest;
use super::metadata::{Dependency, Kind, Metadata, Package};
use crate::config::{Boundary, CONFIG_FILE, Pattern};
use crate::rule::{Finding, Location};

/// Every diagnostic for `boundaries` over `metadata`, in the order DES-0002 section 3.2
/// defines: violations sorted by crate, dependency, kind, target and line, then
/// boundaries that match no workspace crate, by boundary number.
///
/// `read_manifest` returns the text of a member's `Cargo.toml`. It is called only for
/// members with a violation, at most once each. When it returns `None`, the member's
/// violations have no line.
pub(super) fn diagnostics(
    boundaries: &[Boundary],
    metadata: &Metadata,
    read_manifest: impl Fn(&Path) -> Option<String>,
) -> Vec<Finding> {
    let members = members(metadata);
    let mut violations = Vec::new();
    for member in &members {
        let mut manifest = None;
        for dependency in &member.dependencies {
            let Some(broken) = first_broken(boundaries, member, dependency) else {
                continue;
            };
            let manifest = manifest.get_or_insert_with(|| {
                read_manifest(&member.manifest_path).and_then(Manifest::parse)
            });
            let line = manifest.as_ref().and_then(|manifest| {
                manifest.line_of(
                    dependency.kind(),
                    dependency.target.as_deref(),
                    dependency.key(),
                )
            });
            violations.push(Violation {
                member,
                dependency,
                broken,
                file: relative_path(&member.manifest_path, &metadata.workspace_root),
                line,
            });
        }
    }
    violations.sort_by(|a, b| a.sort_key().cmp(&b.sort_key()));
    let mut findings: Vec<Finding> = violations.iter().map(Violation::finding).collect();
    findings.extend(
        boundaries
            .iter()
            .enumerate()
            .filter(|(_, boundary)| !members.iter().any(|m| boundary.from.matches(&m.name)))
            .map(|(index, boundary)| stale(index + 1, boundary)),
    );
    findings
}

/// The workspace members, in the order `cargo metadata` lists the packages.
fn members(metadata: &Metadata) -> Vec<&Package> {
    metadata
        .packages
        .iter()
        .filter(|package| metadata.workspace_members.contains(&package.id))
        .collect()
}

/// The first boundary, in file order, that `dependency` of `member` breaks.
fn first_broken<'b>(
    boundaries: &'b [Boundary],
    member: &Package,
    dependency: &Dependency,
) -> Option<Broken<'b>> {
    boundaries.iter().enumerate().find_map(|(index, boundary)| {
        let checked = dependency.kind() != Kind::Dev || boundary.include_dev;
        if !checked || !boundary.from.matches(&member.name) {
            return None;
        }
        let pattern = boundary
            .deny
            .iter()
            .find(|pattern| pattern.matches(&dependency.name))?;
        Some(Broken {
            number: index + 1,
            boundary,
            pattern,
        })
    })
}

/// The boundary a declaration breaks, and the `deny` entry that matched.
struct Broken<'b> {
    /// The boundary's 1-based number in file order.
    number: usize,
    boundary: &'b Boundary,
    pattern: &'b Pattern,
}

/// One declaration that breaks a boundary.
struct Violation<'a> {
    member: &'a Package,
    dependency: &'a Dependency,
    broken: Broken<'a>,
    /// The member's `Cargo.toml`, relative to the workspace root.
    file: String,
    line: Option<u32>,
}

/// The sort key of a violation: crate, dependency, kind, target (none first), line
/// (none last), and the declaration's key as a last tie-break.
type SortKey<'a> = (
    &'a str,
    &'a str,
    Kind,
    Option<&'a str>,
    (bool, Option<u32>),
    &'a str,
);

impl Violation<'_> {
    fn sort_key(&self) -> SortKey<'_> {
        (
            &self.member.name,
            &self.dependency.name,
            self.dependency.kind(),
            self.dependency.target.as_deref(),
            (self.line.is_none(), self.line),
            self.dependency.key(),
        )
    }

    fn finding(&self) -> Finding {
        let Self {
            member,
            dependency,
            broken,
            file,
            line,
        } = self;
        let Broken {
            number,
            boundary,
            pattern,
        } = broken;
        let kind = dependency.kind();
        let mut message = format!(
            "`{}` has a {kind} dependency on `{}`",
            member.name, dependency.name
        );
        if let Some(rename) = &dependency.rename {
            message.push_str(&format!(" (declared as `{rename}`)"));
        }
        if dependency.optional {
            message.push_str(" (optional)");
        }
        if let Some(target) = &dependency.target {
            message.push_str(&format!(" for target `{target}`"));
        }
        message.push_str(&format!(
            ", which architecture boundary #{number} forbids (from = \"{}\", deny entry \
             \"{pattern}\").",
            boundary.from
        ));
        if let Some(reason) = &boundary.reason {
            message.push_str(&format!(" Reason: {reason}"));
        }
        let section = match &dependency.target {
            None => format!("[{}]", kind.table()),
            Some(target) => format!("[target.'{target}'.{}]", kind.table()),
        };
        let help = format!(
            "Remove `{}` from {section} in {file}, or move the code that needs `{}` to a \
             crate that boundary #{number} allows. Changing the boundary or adding an \
             exception is a policy change and needs its own review.",
            dependency.key(),
            dependency.name
        );
        Finding {
            message,
            location: Some(Location {
                file: file.clone(),
                line: *line,
            }),
            help: Some(help),
            output: None,
        }
    }
}

/// The diagnostic for boundary `number`, whose `from` matches no workspace member
/// (DES-0002 R-031).
fn stale(number: usize, boundary: &Boundary) -> Finding {
    Finding {
        message: format!(
            "Architecture boundary #{number} (from = \"{}\") matches no workspace crate, so it \
             checks nothing.",
            boundary.from
        ),
        location: Some(Location {
            file: CONFIG_FILE.to_owned(),
            line: boundary.line,
        }),
        help: Some(
            "Fix the crate name or pattern in `from`, or remove the boundary in a reviewed \
             change."
                .to_owned(),
        ),
        output: None,
    }
}

/// `path` relative to `root`, with `/` separators. A path outside `root` is kept whole.
fn relative_path(path: &Path, root: &Path) -> String {
    let Ok(relative) = path.strip_prefix(root) else {
        return path.to_string_lossy().into_owned();
    };
    let parts: Vec<_> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::config::Pattern;

    fn pattern(text: &str) -> Pattern {
        Pattern::parse(text).expect("valid pattern")
    }

    fn boundary(from: &str, deny: &[&str]) -> Boundary {
        Boundary {
            from: pattern(from),
            deny: deny.iter().map(|text| pattern(text)).collect(),
            include_dev: false,
            reason: None,
            line: Some(3),
        }
    }

    fn dep(name: &str) -> Dependency {
        Dependency {
            name: name.to_owned(),
            rename: None,
            kind: None,
            optional: false,
            target: None,
        }
    }

    fn package(name: &str, dependencies: Vec<Dependency>) -> Package {
        Package {
            id: format!("{name} 0.1.0"),
            name: name.to_owned(),
            manifest_path: PathBuf::from(format!("/w/crates/{name}/Cargo.toml")),
            dependencies,
        }
    }

    fn metadata(packages: Vec<Package>, members: &[&str]) -> Metadata {
        Metadata {
            packages,
            workspace_members: members.iter().map(|name| format!("{name} 0.1.0")).collect(),
            workspace_root: PathBuf::from("/w"),
        }
    }

    fn run(boundaries: &[Boundary], metadata: &Metadata) -> Vec<Finding> {
        diagnostics(boundaries, metadata, |_| None)
    }

    // DES-0002 T-009: R-011.
    #[test]
    fn from_matches_only_workspace_members() {
        let metadata = metadata(
            vec![
                package("a", vec![dep("serde")]),
                package("ext", vec![dep("serde")]),
            ],
            &["a"],
        );
        let findings = run(&[boundary("*", &["serde"])], &metadata);
        assert_eq!(findings.len(), 1, "{findings:#?}");
        assert!(
            findings[0]
                .message
                .starts_with("`a` has a normal dependency on `serde`")
        );
        let location = findings[0].location.as_ref().expect("location");
        assert_eq!(location.file, "crates/a/Cargo.toml");
        assert_eq!(location.line, None);
    }

    // DES-0002 T-023, T-025: R-025, R-026.
    #[test]
    fn cites_the_first_boundary_that_checks_the_kind() {
        let mut dev = dep("my-infra");
        dev.kind = Some(Kind::Dev);
        let metadata = metadata(
            vec![package("my-domain", vec![dep("my-infra"), dev])],
            &["my-domain"],
        );
        let mut second = boundary("my-*", &["my-infra"]);
        second.include_dev = true;
        let findings = run(&[boundary("my-domain", &["my-infra"]), second], &metadata);
        assert_eq!(findings.len(), 2, "{findings:#?}");
        assert!(findings[0].message.contains("normal") && findings[0].message.contains("#1"));
        assert!(findings[1].message.contains("dev") && findings[1].message.contains("#2"));
    }

    // DES-0002 T-031 at unit level: R-032.
    #[test]
    fn sorts_violations_then_stale_boundaries() {
        let mut build = dep("x");
        build.kind = Some(Kind::Build);
        let mut targeted = dep("x");
        targeted.target = Some("cfg(unix)".to_owned());
        let metadata = metadata(
            vec![
                package(
                    "b",
                    vec![build, targeted, dep("x"), dep("my_x"), dep("my-x")],
                ),
                package("a", vec![dep("x")]),
            ],
            &["b", "a"],
        );
        let boundaries = [
            boundary("nothing-*", &["x"]),
            boundary("*", &["*x"]),
            boundary("gone", &["x"]),
        ];
        let findings = run(&boundaries, &metadata);
        let summary: Vec<String> = findings
            .iter()
            .map(|finding| {
                finding
                    .message
                    .split(", which")
                    .next()
                    .unwrap_or("")
                    .to_owned()
            })
            .collect();
        assert_eq!(
            summary,
            [
                "`a` has a normal dependency on `x`",
                "`b` has a normal dependency on `my-x`",
                "`b` has a normal dependency on `my_x`",
                "`b` has a normal dependency on `x`",
                "`b` has a normal dependency on `x` for target `cfg(unix)`",
                "`b` has a build dependency on `x`",
                "Architecture boundary #1 (from = \"nothing-*\") matches no workspace crate, so it checks nothing.",
                "Architecture boundary #3 (from = \"gone\") matches no workspace crate, so it checks nothing.",
            ]
        );
        let stale = findings[6].location.as_ref().expect("location");
        assert_eq!((stale.file.as_str(), stale.line), ("foundry.toml", Some(3)));
    }

    #[test]
    fn lines_come_from_the_manifest_and_missing_lines_sort_last() {
        let mut renamed = dep("x");
        renamed.rename = Some("alias".to_owned());
        let metadata = metadata(vec![package("a", vec![dep("x"), renamed])], &["a"]);
        let findings = diagnostics(&[boundary("a", &["x"])], &metadata, |path| {
            assert_eq!(path, Path::new("/w/crates/a/Cargo.toml"));
            Some("[dependencies]\nalias = { package = \"x\" }\n".to_owned())
        });
        let lines: Vec<Option<u32>> = findings
            .iter()
            .map(|finding| finding.location.as_ref().and_then(|l| l.line))
            .collect();
        assert_eq!(lines, [Some(2), None]);
        assert!(findings[0].message.contains("(declared as `alias`)"));
    }

    // DES-0002 T-029: R-029, R-030.
    #[test]
    fn message_and_help_name_every_part() {
        let mut dependency = dep("my-infra");
        dependency.rename = Some("infra".to_owned());
        dependency.optional = true;
        dependency.target = Some("cfg(unix)".to_owned());
        let metadata = metadata(vec![package("my-domain", vec![dependency])], &["my-domain"]);
        let mut rule = boundary("my-domain", &["my-*"]);
        rule.reason = Some("No I/O in domain.".to_owned());
        let findings = run(&[rule], &metadata);
        assert_eq!(
            findings[0].message,
            "`my-domain` has a normal dependency on `my-infra` (declared as `infra`) (optional) \
             for target `cfg(unix)`, which architecture boundary #1 forbids (from = \
             \"my-domain\", deny entry \"my-*\"). Reason: No I/O in domain."
        );
        assert_eq!(
            findings[0].help.as_deref(),
            Some(
                "Remove `infra` from [target.'cfg(unix)'.dependencies] in \
                 crates/my-domain/Cargo.toml, or move the code that needs `my-infra` to a \
                 crate that boundary #1 allows. Changing the boundary or adding an exception \
                 is a policy change and needs its own review."
            )
        );
    }

    #[test]
    fn relative_paths_use_slashes() {
        assert_eq!(
            relative_path(Path::new("/w/crates/a/Cargo.toml"), Path::new("/w")),
            "crates/a/Cargo.toml"
        );
    }

    #[cfg(unix)]
    #[test]
    fn paths_outside_the_root_stay_whole() {
        assert_eq!(
            relative_path(Path::new("/elsewhere/x/Cargo.toml"), Path::new("/w")),
            "/elsewhere/x/Cargo.toml"
        );
    }
}
