# DES-0002: Crate dependency boundaries

| Field | Value |
|---|---|
| Status | Proposed |
| Author(s) | AI-Native Rust Foundry maintainers |
| Created | 2026-11-30 |
| Supersedes | — |
| Superseded by | — |
| Amends | — |
| Amended by | — |

## 1. Background / Context (Required)

The [charter](../../charter.md) names "layers start to depend on each other" as the first way code gets worse under AI-assisted change. Goal G1 asks Foundry to stop changes that quietly break the architecture. Principle 2 ("code first") says crate boundaries are the strongest architecture tool Rust has: if `my-domain` does not list `my-infra` in its `Cargo.toml`, the compiler will not let it use `my-infra`. But one added line in `Cargo.toml` removes that protection. Nothing in Cargo stops this line from being added, and in a large diff a reviewer can easily miss it.

[DES-0001](DES-0001-cli-config-and-check-model.md) defines the check model this design uses: rules, levels (`allow` | `warn` | `deny`), the four result statuses (`passed` | `failed` | `error` | `not-run`), diagnostics (rule id, level, message, optional location `{file, line}`, optional help), `[[exceptions]]`, exit codes, and the human and JSON reporters. This design only defines the rule `arch.crate-dependency` and the `[[architecture.boundaries]]` config table.

Facts this design relies on:

- `cargo metadata --format-version 1 --no-deps` prints every workspace member with its declared dependencies, and the `workspace_root`. Each dependency entry has `name` (the real package name), `rename` (the key used in `Cargo.toml`, if renamed), `kind` (`null` for normal, `"build"`, `"dev"`), `optional`, `target` (a `cfg(...)` or target triple, if target-specific) and `path` or `source`. With `--no-deps`, Cargo does not resolve the graph, does not need the registry index, and does not run build scripts ([cargo metadata docs](https://doc.rust-lang.org/cargo/commands/cargo-metadata.html)).
- When run as `cargo foundry`, Cargo sets the `CARGO` environment variable to the cargo binary that started Foundry. This can be a different toolchain than `cargo` on `PATH`.
- A dependency can be renamed: `infra = { package = "my-infra", path = "../my-infra" }` ([renaming dependencies](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html#renaming-dependencies-in-cargotoml)). Code then uses `infra::...`, but the real package is still `my-infra`.
- A package's library target can have a different name than the package (`[lib] name = "storage"`).
- crates.io package names are ASCII letters, digits, `-` and `_`. crates.io treats `-` and `_` as the same, and ignores case, for name uniqueness. Path and workspace crates can use other characters.
- [cargo-deny `bans`](https://embarkstudios.github.io/cargo-deny/checks/bans/cfg.html) can deny a crate for the whole graph, and can allow only listed direct parents (`wrappers`). It works on the resolved graph and has no globs over crate names.

## 2. Problem Definition (Required)

A Rust workspace that splits its code into layered crates (for example domain, infrastructure, API) has no written, checked record of which crate may depend on which. The intended layering lives in people's heads or in prose such as `AGENTS.md`, which agents do not always follow. An agent that needs a type from `my-infra` while editing `my-domain` will often add the dependency, because that makes the code compile and the tests pass. Each such edge is small, but they add up until the layers no longer exist. The people affected are maintainers of long-lived multi-crate workspaces who let agents make changes.

Foundry's MVP needs at least one architecture check, and the charter (Section 9) asks for a real gap. We believe existing tools do not cover this case well (Section 4.1), but this is a claim still to be checked by trying cargo-deny side by side (Section 5 and Section 8 follow-ups).

### 2.1 Goals (Required)

- Let a project write down, in `foundry.toml`, which workspace crates must not directly depend on which crates.
- Report every declared dependency that breaks one of these boundaries, the same way every time, with no network and no LLM.
- Make each diagnostic say what is wrong, why (which boundary and its reason), and how to fix it, for people and agents (G3).
- Close the obvious ways around the check: renamed, optional, target-specific and build dependencies, and boundaries that no longer match any crate.
- Let Cargo's own data (`cargo metadata`) decide what is a violation (principle 4). The manifest is parsed only to find a line number for display.

### 2.2 Non-goals

- Transitive boundaries (`a -> b -> c` when only `a -> c` is denied). See Section 3.5 and Section 7.
- Module-level or file-level boundaries inside a crate. Projects should use crates and visibility for this (principle 2).
- Allow-list boundaries ("`my-domain` may depend only on ..."). See Section 7.
- Checking the graph after feature or platform resolution.
- Detecting code shared without a Cargo dependency (`include!`, `#[path]`, copied code, FFI, generated code).
- Replacing cargo-deny for third-party bans, licenses, duplicates or advisories.
- Incremental `--changed` mode, SARIF output, plugins.

## 3. Solution (Required)

### 3.1 Overview

```toml
schema-version = 1

[rules]
"arch.crate-dependency" = "deny"

[[architecture.boundaries]]
from = "my-domain"
deny = ["my-infra", "my-api-*", "sqlx"]
reason = "Domain logic must stay free of I/O so it can be tested without a database."

[[architecture.boundaries]]
from = "my-api-*"
deny = ["my-infra-postgres"]
include-dev = true
```

When the rule is enabled, Foundry runs `cargo metadata --no-deps` once, checks each workspace member's declared direct dependencies against the boundaries, and gives the diagnostics to the DES-0001 engine, which applies exceptions, sets the status and picks the exit code. Section 3.2 defines the behavior. Section 3.3 lists it as rules.

### 3.2 Detailed design (Required)

**Config: `[[architecture.boundaries]]`.** This is an array of tables. Each entry has these keys:

| Key | Type | Required | Default | Meaning |
|---|---|---|---|---|
| `from` | string (pattern) | yes | — | Workspace crates this boundary applies to. Must be unique across boundaries. |
| `deny` | non-empty array of strings (patterns) | yes | — | Crates that `from` crates must not depend on directly. They can be workspace or external crates. |
| `include-dev` | boolean | no | `false` | Also check `[dev-dependencies]`. |
| `reason` | non-empty string | no | — | Why the boundary exists. It is shown in diagnostics. |

Any other key, a wrong type, an empty `deny`, an empty `reason`, a bad pattern, or two boundaries with the same `from` string is a config error (exit 2, per DES-0001). The `from` string is the boundary's identity when `foundry.toml` is compared across commits (Section 3.5). Boundaries are also numbered from 1 in file order. The number is shown as `#N` in diagnostics.

**Patterns.** A pattern is a non-empty string of ASCII characters from `[A-Za-z0-9_*-]`. `*` matches zero or more characters. Every other character matches itself, ignoring ASCII case, except that `-` and `_` match each other. Matching covers the whole name. For example, `my-api-*` matches `my-api-http` and `My_Api_Grpc`, but does not match `my-api` or `other-my-api-x`. `*` alone matches every name. A crate name with non-ASCII characters can only be matched by the parts of a pattern that are `*`. Patterns are simple, so matching is always fast.

**What is matched.**

- `from` is matched only against workspace member package names (members listed in `workspace_members`).
- `deny` is matched against each dependency's real package name (`dependencies[].name`). It is never matched against the rename key or the library target name. A boundary on `my-infra` therefore still catches `infra = { package = "my-infra" }` and a library renamed with `[lib] name`.
- A `deny` entry may name an external crate (for example `sqlx`). Before anyone adds it, an external crate is not in the graph, so a `deny` entry that matches no dependency is normal and produces no diagnostic.

**Dependency kinds and forms.**

| Declaration | Checked |
|---|---|
| `[dependencies]` (normal) | Always |
| `[build-dependencies]` | Always |
| `[dev-dependencies]` | Only when the boundary has `include-dev = true` |
| `optional = true` | Always, whatever features are enabled |
| `[target.'cfg(...)'.dependencies]` and the build/dev forms | Always, whatever the host platform. The kind rules above still apply. |
| `foo.workspace = true` (inherited) | Always. `cargo metadata` reports the real package. |

Only direct dependencies are checked. Using declared dependencies, not the resolved graph, makes the result the same on every platform and feature set, and needs no network.

**When a declaration breaks a boundary.** A declaration is one entry in `dependencies[]` of one member. It breaks a boundary when all three hold: the boundary's `from` matches the member, one of its `deny` patterns matches the dependency's package name, and the boundary checks the declaration's kind (normal and build always, dev only with `include-dev = true`). Each declaration that breaks at least one boundary gives exactly one diagnostic, which cites the first such boundary in file order. A package declared in both `[dependencies]` and `[build-dependencies]` gives two diagnostics, because both lines must be removed.

**Running Cargo.** Foundry chooses the Cargo program as DES-0001 R-006 defines, and runs it with `metadata --format-version 1 --no-deps`, plus `--manifest-path PATH` when the user gave one.

**Workspace root.** All diagnostic paths are relative to `workspace_root` from the cargo metadata output, with `/` separators. This design assumes DES-0001 loads `foundry.toml` from that same directory (Section 7).

**Diagnostics for a violation.**

- `level`: the rule's level.
- `location.file`: the depending crate's `Cargo.toml` (for example `crates/my-domain/Cargo.toml`).
- `location.line`: the 1-based line of the dependency key. Foundry parses the manifest with `toml_edit` spans and looks up the rename key if there is one, otherwise the package name, in the section for the declaration's kind and target. Target tables are found by comparing the parsed target key exactly to metadata's `target` string. For the table form `[dependencies.foo]`, the line of that header is used. If the key cannot be found, or the manifest and Cargo's data disagree, the diagnostic is still produced with `"line": null`.
- `{section}` is built from Cargo's data, not copied from the file: `[dependencies]`, `[build-dependencies]`, `[dev-dependencies]`, or `[target.'{target}'.dependencies]` (and the build/dev forms) for target-specific declarations.
- `message` template (parts in brackets appear only when they apply):

  `` `{crate}` has a {normal|build|dev} dependency on `{dep}`[ (declared as `{key}`)][ (optional)][ for target `{target}`], which architecture boundary #{n} forbids (from = "{from}", deny entry "{pattern}").[ Reason: {reason}] ``

- `help` template:

  `` Remove `{key}` from {section} in {file}, or move the code that needs `{dep}` to a crate that boundary #{n} allows. Changing the boundary or adding an exception is a policy change and needs its own review. ``

Example (JSON shape as defined by DES-0001):

```json
{
  "rule": "arch.crate-dependency",
  "level": "deny",
  "message": "`my-domain` has a normal dependency on `my-infra` (declared as `infra`), which architecture boundary #1 forbids (from = \"my-domain\", deny entry \"my-infra\"). Reason: Domain logic must stay free of I/O so it can be tested without a database.",
  "location": { "file": "crates/my-domain/Cargo.toml", "line": 12 },
  "help": "Remove `infra` from [dependencies] in crates/my-domain/Cargo.toml, or move the code that needs `my-infra` to a crate that boundary #1 allows. Changing the boundary or adding an exception is a policy change and needs its own review.",
  "output": null,
  "excepted": null
}
```

**Stale boundaries.** If a crate is renamed, a boundary whose `from` no longer matches anything would check nothing without anyone noticing. So each boundary whose `from` matches no workspace member produces a diagnostic:

- location: `foundry.toml`, at the line of that boundary's `[[architecture.boundaries]]` header;
- message: `` Architecture boundary #{n} (from = "{from}") matches no workspace crate, so it checks nothing. ``
- help: `` Fix the crate name or pattern in `from`, or remove the boundary in a reviewed change. ``

**Order.** Violation diagnostics are sorted by these keys, in order: depending crate name, dependency package name, kind (normal, build, dev), target, line. Strings are compared byte by byte, with no case or `-`/`_` normalization. Targets are compared as the raw `target` string from cargo metadata, with no target first. Diagnostics with `"line": null` come after those with a line. Stale-boundary diagnostics come after all violations, sorted by boundary number. The rule returns its diagnostics in this order, and the DES-0001 engine keeps it (DES-0001 R-058). Two runs on the same tree give the same output, byte for byte.

**Results.**

- No boundaries configured: status `passed`, with the note `no architecture boundaries configured`. `cargo metadata` is not run.
- Cargo cannot be started: status `error`, with an error reason (the result's `error` field) naming the program and the operating system error. Through the CLI this case does not reach the rule: DES-0001 root discovery runs the same Cargo program first and exits 2 (DES-0001 R-005).
- `cargo metadata` exits non-zero: status `error`, with an error reason that includes the last 20 lines of Cargo's stderr.
- As DES-0001 defines, an `error` result has `diagnostics: []`.
- `cargo metadata` output cannot be parsed: status `error`.
- Otherwise: `failed` if any diagnostic is not excepted, else `passed`. An `error` is never shown as `passed`.
- Default level: `deny`.

**Exceptions.** Exceptions (DES-0001) match against `location.file`. For this rule, that file is a whole `Cargo.toml` (or `foundry.toml` for stale boundaries). So an exception covers every violation in the matched file, both the existing ones and any added later, to any denied crate. Use exact file paths, not `**`, and write a reason that names the dependencies that are allowed, for example `path = "crates/legacy/Cargo.toml", reason = "Allows legacy -> my-infra until #12"`. Excepted diagnostics are still reported with their reason, so reviewers and agents can see new ones.

**`cargo foundry explain arch.crate-dependency`** prints what the rule checks, the config keys and their defaults, the pattern rules, which dependency kinds are checked, what it does not check (Section 2.2), the known bypasses (Section 3.5), and the example from Section 3.1.

**Implementation note.** Matching and diagnostic building live in `foundry-core` as pure functions over parsed metadata. Unit tests can call them without spawning Cargo. `toml_edit` is a new dependency of `foundry-core`, used only for line lookup.

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | A boundary whose `from` is missing or not a string, or whose `deny` is missing, not an array of strings, or empty, MUST be a config error. | Otherwise a malformed boundary would be treated as no boundary. | T-001 |
| R-002 | A boundary whose `include-dev` is present and not a boolean MUST be a config error. | Same as R-001. | T-002 |
| R-003 | A boundary whose `reason` is present and not a non-empty string MUST be a config error. | An empty reason explains nothing. | T-003 |
| R-004 | A boundary entry with a key other than `from`, `deny`, `include-dev` or `reason` MUST be a config error. | A typo such as `include_dev` would otherwise quietly turn a check off. | T-004 |
| R-005 | Two boundaries with the same `from` string MUST be a config error. | `from` is the boundary's identity for policy-weakening comparison (Section 3.5). | T-005 |
| R-006 | A pattern that is empty or contains a character outside `[A-Za-z0-9_*-]` MUST be a config error. | Keeps matching simple and the same in every implementation. | T-006 |
| R-007 | A pattern MUST match a name only if it covers the whole name. | Predictable matching. `my-api-*` should not catch `other-my-api-x`. | T-007 |
| R-008 | `*` in a pattern MUST match zero or more characters. | Lets one entry cover a family of crates, including new ones. | T-007 |
| R-009 | Pattern matching MUST ignore ASCII case. | A spelling mismatch would otherwise hide a violation. crates.io treats names that differ only in case as the same. | T-008 |
| R-010 | Pattern matching MUST treat `-` and `_` as equal. | Same reason as R-009. | T-008 |
| R-011 | `from` MUST be matched only against workspace member package names. | Foundry governs the project's own crates, not third-party ones. | T-009 |
| R-012 | `deny` MUST be matched against each dependency's real package name. | Otherwise a rename would bypass the boundary. | T-010 |
| R-013 | `deny` MUST NOT be matched against a dependency's rename key or library target name. | Those are local aliases, not the crate's identity. | T-011 |
| R-014 | The rule MUST check only direct dependencies declared by the depending crate. | Matches the MVP scope. Transitive checks need a different design (Section 7). | T-012 |
| R-015 | Normal and build dependencies MUST be checked. | Build scripts are shipped code. | T-013 |
| R-016 | Dev-dependencies MUST NOT be checked unless the boundary sets `include-dev = true`. | Test-only code often needs fixtures from other layers. | T-013, T-014 |
| R-017 | Optional and target-specific dependencies MUST be checked whatever features are enabled and whatever the host platform is. | Otherwise the result would depend on the machine, and `optional = true` would be a way around the check. | T-015 |
| R-018 | A `deny` pattern that matches no dependency MUST NOT produce a diagnostic. | External crates are often denied before anyone adds them. | T-016 |
| R-019 | The rule MUST read dependencies from `cargo metadata --format-version 1 --no-deps`, passing `--manifest-path` when given. | Reuses Cargo's own parsing (principle 4). | T-017 |
| R-020 | The rule MUST choose the Cargo program as DES-0001 R-006 defines. | Uses the same toolchain that started Foundry, so every implementation reads the same metadata. | T-019, T-021 |
| R-021 | The rule MUST NOT need network access. | Principle 3: the same result every time, offline. | T-018 |
| R-022 | If Cargo cannot be started, the result MUST be `error` with an error reason (the result's `error` field) naming the program and the operating system error. Through the CLI, DES-0001 root discovery fails first and exits 2 (DES-0001 R-005). | G2: a check that did not run is never shown as passed. | T-021 |
| R-023 | If `cargo metadata` exits non-zero, the result MUST be `error` with an error reason that includes the last 20 lines of Cargo's stderr. | G2, and the user needs Cargo's message to fix it. | T-020 |
| R-024 | If the `cargo metadata` output cannot be parsed, the result MUST be `error`. | G2. | T-022 |
| R-025 | The rule MUST produce exactly one diagnostic for each declaration that breaks at least one boundary. | Each diagnostic matches one line to fix. No duplicates. | T-023, T-024 |
| R-026 | A violation diagnostic MUST cite the first boundary in file order that the declaration breaks, as defined in Section 3.2. | Every implementation cites the same boundary. | T-023, T-025 |
| R-027 | A violation's `location.file` MUST be the depending crate's `Cargo.toml` path relative to `workspace_root`, with `/` separators. | Exceptions match on this path, and agents need the exact file to edit. | T-026, T-027 |
| R-028 | A violation's `location.line` SHOULD be the line found as described in Section 3.2. Setting it to `null` is acceptable only when the key cannot be found or the manifest and Cargo's data disagree. | Agents and people need the exact place to edit. | T-026, T-028 |
| R-029 | A violation message MUST name the depending crate, the dependency's package name, its kind, its rename key (if renamed), its target (if target-specific), the boundary number, the matched `from` and `deny` patterns, and the boundary's `reason` (if set). | G3: say what is wrong and why. | T-029 |
| R-030 | A violation's `help` MUST say how to remove or move the dependency, and that changing the boundary or adding an exception is a policy change needing its own review. | G3 and principle 8: the fix is to change the code, not the policy. | T-029 |
| R-031 | Each boundary whose `from` matches no workspace member MUST produce a diagnostic located at that boundary's header in `foundry.toml`. | Otherwise a crate rename would quietly turn a boundary off (G1). | T-030 |
| R-032 | Diagnostics MUST be ordered as specified in Section 3.2. | Principle 3. Stable output for CI diffs and agents. | T-031 |
| R-033 | With no boundaries configured, the result MUST be `passed`. | Nothing is configured, so nothing is broken. | T-032 |
| R-034 | With no boundaries configured, the result SHOULD carry the note `no architecture boundaries configured`. Leaving it out is acceptable only in reporters that cannot show notes. | The user should not think something was checked (principle 11). | T-032 |
| R-035 | With no boundaries configured, the rule MUST NOT run `cargo metadata`. | Avoids a needless Cargo call and a needless `error`. | T-033 |
| R-036 | When `arch.crate-dependency` is not listed in `[rules]`, its level MUST be `deny`. | Boundaries are opt-in through config. Once written down, they should block. | T-034 |
| R-037 | Exceptions for this rule MUST be matched against `location.file` as defined in R-027 and R-031. | Lets teams record existing violations without hiding them (principles 9 and 10). | T-035, T-036, T-037 |
| R-038 | `cargo foundry explain arch.crate-dependency` MUST print what the rule checks, its config keys and defaults, the pattern rules, the checked dependency kinds, what it does not check, the known bypasses, and an example. | G3: agents and people can learn the rule, and its limits, without reading the source. | T-038 |

### 3.4 Compatibility and migration

This is a new rule and a new config table under `schema-version = 1`. No existing users are affected. A workspace with no boundaries passes.

To adopt the rule step by step (G5), a project adds boundaries one at a time. Existing violations can be recorded as `[[exceptions]]` with a reason. Such an exception covers every violation in the matched `Cargo.toml`, including any new forbidden dependency added to that crate later, so it does not stop new violations in that crate. Excepted diagnostics stay visible in the output. Use exact paths and name the allowed dependencies in the reason (Section 3.2). Narrower matching is an open question (Section 7).

Later additions (transitive mode, allow-lists, more per-boundary keys) are planned as optional keys whose defaults keep today's behavior, so `schema-version` can stay 1. A change to the meaning of an existing key would need a new schema version.

### 3.5 Security and risk

- **Running Cargo.** `cargo metadata --no-deps` does not run build scripts or proc-macros. But Foundry runs whatever `cargo` the environment selects (`$CARGO` or `PATH`), and that is often a rustup proxy. A repository's `rust-toolchain.toml` or `.cargo/config.toml` can choose a toolchain or settings that run other programs, or make rustup download a toolchain over the network. Also, `tool.clippy` and `tool.test` build and run the project's code. Running Foundry on an untrusted repository is not safe.
- **Config input.** Patterns use a small ASCII character set and a simple glob, so matching is always fast.
- **Weakening the policy.** All of these are edits to `foundry.toml`. Boundaries are compared between the base and the current version by their exact `from` string (unique, R-005). These edits weaken the policy:
  - a boundary removed, or its `from` changed (the old `from` is then missing, which counts as a removed boundary);
  - a `deny` entry removed or changed (any base entry not present, exactly, in the current list);
  - `include-dev` changed from `true` to `false` (or removed);
  - the rule's level lowered, or a new exception added.

  The shared MVP spec already has `integrity.policy-weakening` report removed boundaries, removed `deny` entries, lowered levels and new exceptions. With the identity above, a changed `from` or `deny` entry is reported as a removal. The `include-dev` change is not in that list. Until the policy-weakening design covers it, it is a known bypass. Approval of intended weakenings is by normal code review and CODEOWNERS on `foundry.toml` (see the policy-weakening design).
- **Known bypasses (principle 11).** These are not detected:
  - indirect paths, for example a new crate `my-domain-helpers` that depends on `my-infra` and is used by `my-domain`. Mitigation: use globs in `from` (`my-domain*`), and see Section 7.
  - renaming a denied crate when the `deny` entry is an exact name.
  - an exception on a `Cargo.toml` also excepts any later forbidden dependency in that crate (Section 3.4).
  - turning `include-dev` from `true` to `false`, until `integrity.policy-weakening` reports it.
  - sharing code without a Cargo dependency (`include!`, `#[path]`, copying, FFI).

  `cargo foundry explain` lists these (R-038).
- **False positives.** Optional or target-specific dependencies that are never built are still reported. This is on purpose (R-017). An exception with a reason covers the rare valid case.

## 4. Alternatives Considered (Required)

### 4.1 Use an existing tool: cargo-deny `bans`

- **Description:** Write `[bans] deny = [{ name = "my-infra", wrappers = ["my-app"] }]` in `deny.toml`, and run `cargo deny check bans`.
- **Pros:** Proven, widely used, already part of many CI setups. Also covers third-party bans and duplicates.
- **Cons (from its documentation, not yet tried side by side):** Rules are written per denied crate as a list of allowed parents, the opposite of how layers are described ("domain must not use infra"). There are no globs over crate names, so `my-api-*` must be spelled out and new crates are missed. Dev-dependencies are excluded only for the whole run, not per boundary. It works on the resolved graph, so results can change with platform and features, and a fresh resolve may need the registry. Exceptions do not require a reason.
- **Why rejected:** On paper, it does not express layered boundaries clearly or safely. This is checked by a follow-up (Section 8). Foundry should still recommend cargo-deny for third-party policy, and does not duplicate that work (principle 4). Generating `deny.toml` from boundaries was also rejected: the translation loses globs and per-boundary dev settings.

### 4.2 Use an existing tool: module-level architecture tools (cargo-modules, `arch_test`-style crates)

- **Description:** Use tools that analyze or test module dependencies inside a crate.
- **Pros:** Finer-grained than crates.
- **Cons:** They check modules, not crate edges in `Cargo.toml`. Some need a full compile or analysis of the source, and their results are not part of a single gated check with exceptions and JSON output.
- **Why rejected:** They solve a different problem. Principle 2 prefers crate boundaries, which the compiler enforces once the `Cargo.toml` edge is controlled.

### 4.3 Plain CI script over `cargo metadata`

- **Description:** A shell or `jq` script in CI that fails when a forbidden edge appears.
- **Pros:** No new tool. Easy to start.
- **Cons:** Every project rewrites the same logic, and the scripts usually miss renames, build or target-specific dependencies and stale names. The messages do not explain the fix, each team handles exceptions differently, and local and CI runs drift apart.
- **Why rejected:** This is the gap Foundry exists to fill (G2, G3).

### 4.4 Check the resolved graph instead of declared dependencies

- **Description:** Run `cargo metadata` without `--no-deps` and use `resolve`.
- **Pros:** Reflects what is actually built. It would allow transitive checks.
- **Cons:** It depends on features and platform, may need the network to resolve, and hides optional dependencies that are not enabled.
- **Why rejected:** It breaks principle 3 for direct checks. It may be reconsidered for a future transitive mode.

### 4.5 Allow-list boundaries

- **Description:** `allow = [...]` lists the only crates `from` may depend on.
- **Pros:** Stricter. New crates are denied by default.
- **Cons:** Third-party dependencies must be listed too, or excluded by a second mechanism. Adoption costs more.
- **Why rejected:** Deferred, not rejected forever (Section 7). Deny-lists are enough for the MVP and easier to adopt (G5).

### 4.6 Do nothing

- **Description:** Rely on code review and on prose in `AGENTS.md` describing the layers.
- **Why rejected:** The charter's evidence is that agents do not reliably follow prose, and reviewers miss one-line `Cargo.toml` edits. G1 asks for a check, not a note (principle 1).

## 5. Testing (Required)

Unless marked "unit", each test runs the real `cargo foundry check --format json` binary against a fixture workspace under `tests/fixtures/`. Only `arch.crate-dependency` is enabled (other rules are set to `"allow"`), and the fixture crates are path dependencies. "Violation" means the domain-depends-on-infra fixture: `my-domain` has `my-infra = { path = "../my-infra" }` at line 8 of `crates/my-domain/Cargo.toml`, and the boundary is `from = "my-domain", deny = ["my-infra"]`. "Fake cargo" means a small script used in place of Cargo. Unit tests call the `foundry-core` functions with hand-built metadata.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | Bad `from` / `deny` | Given boundaries with (a) no `from`, (b) `from = 1`, (c) `deny = "my-infra"`, (d) `deny = []`, when check runs | Each case: config error naming the boundary and key, exit 2, no rule results | R-001 |
| T-002 | Bad `include-dev` | Given `include-dev = "yes"`, when check runs | Config error, exit 2 | R-002 |
| T-003 | Bad `reason` | Given (a) `reason = ""`, (b) `reason = 5`, when check runs | Config error for each case, exit 2 | R-003 |
| T-004 | Unknown key | Given a boundary with `include_dev = true`, when check runs | Config error naming `include_dev`, exit 2 | R-004 |
| T-005 | Duplicate `from` | Given two boundaries with `from = "my-domain"`, when check runs | Config error naming both boundaries, exit 2 | R-005 |
| T-006 | Invalid pattern | Given (a) `from = ""`, (b) `deny = ["my-infra?"]`, (c) `deny = ["my infra"]`, (d) `deny = ["café"]`, when check runs | Config error for each case, exit 2 | R-006 |
| T-007 | Glob and whole name | Given `my-domain` depending on `my-api-http`, `my-api` and `other-my-api-x` with `deny = ["my-api-*"]`. Separately, `my-domain` depending on `my-infra` with `deny = ["my-infra*"]`. When check runs | First: exactly one diagnostic, for `my-api-http`, exit 1. Second: one diagnostic (`*` matched zero characters), exit 1 | R-007, R-008 |
| T-008 | Case and `-`/`_` | Given `my-domain` depending on `my_infra` with `deny = ["my-infra"]`. Separately, `deny = ["My-Infra"]` against `my-infra`. When check runs | Both: one diagnostic, exit 1 | R-009, R-010 |
| T-009 | `from` covers only members (unit) | Given metadata whose `workspace_members` holds only `a`, and whose `packages` also holds non-member `ext` depending on `serde`. `a` depends on `serde`. Boundary `from = "*"`, `deny = ["serde"]` | One diagnostic, for `a -> serde`. None for `ext` | R-011 |
| T-010 | Renamed dependency | Given `infra = { package = "my-infra", path = "../my-infra" }` in `my-domain`, `deny = ["my-infra"]`, when check runs | One diagnostic. The message contains ``(declared as `infra`)``. Help names `infra`. Exit 1 | R-012 |
| T-011 | Rename key and lib name not matched | Given the T-010 rename with `deny = ["infra"]`. Separately, `my-infra` with `[lib] name = "storage"` and `deny = ["storage"]`. When check runs | Both: passed, no diagnostics, exit 0 | R-013 |
| T-012 | Transitive path not reported | Given `my-domain -> my-shared -> my-infra` and the boundary `my-domain` deny `my-infra`, when check runs | Passed, exit 0 | R-014 |
| T-013 | Build and dev kinds | Given `my-domain` with `my-infra` in `[build-dependencies]` and `my-infra-test` in `[dev-dependencies]`, `deny = ["my-infra*"]`, when check runs | One diagnostic, kind `build`, for `my-infra`. None for the dev-dependency. Exit 1 | R-015, R-016 |
| T-014 | `include-dev = true` | Given T-013 with `include-dev = true`, when check runs | Two diagnostics (build and dev). Exit 1 | R-016 |
| T-015 | Optional and target-specific | Given `my-infra` as `optional = true` (feature off), and `my-infra-win` only under `[target.'cfg(windows)'.dependencies]`, run on Linux, `deny = ["my-infra*"]`, when check runs | Two diagnostics. One message contains `(optional)`, the other ``for target `cfg(windows)` ``. Exit 1 | R-017 |
| T-016 | Deny entry matches nothing | Given `deny = ["sqlx"]` and no crate depending on `sqlx`, when check runs | Passed, no diagnostics, exit 0 | R-018 |
| T-017 | `--manifest-path` | Given the violation fixture, run from another directory with `--manifest-path <fixture>/Cargo.toml` | One diagnostic with the same location as T-026. Exit 1 | R-019 |
| T-018 | Offline | Given the violation fixture and an empty `CARGO_HOME`, run in a sandbox with no network, when check runs | Same JSON as a run with network. Exit 1 | R-021 |
| T-019 | `$CARGO` is used | Given the violation fixture, `CARGO` set to a wrapper that logs its arguments and runs the real cargo, and a fake cargo first on `PATH` that exits 1, when check runs | One diagnostic, exit 1. The wrapper log shows `metadata --format-version 1 --no-deps` | R-020 |
| T-020 | Broken manifest | Given `my-domain/Cargo.toml` with a TOML syntax error and one boundary, when check runs | Rule status `error`, `results[].error` includes Cargo's stderr tail, `diagnostics` is `[]`, status is not `passed`, exit 1 | R-023 |
| T-021 | Cargo cannot be started (unit) | A `foundry-core` test calls the rule through the library API with one boundary, a given workspace root, and the Cargo program `/does/not/exist/cargo` (as DES-0003 T-012 does). Through the CLI this case exits 2 at root discovery (DES-0001 T-033) | Rule status `error`. The error reason names `/does/not/exist/cargo` and the start failure. `diagnostics` is `[]` | R-020, R-022 |
| T-022 | Unparseable output | Given one boundary, `CARGO` unset, and a fake cargo first on `PATH` that prints `{not json` and exits 0 for `metadata`, and passes `locate-project` to the real cargo, when check runs | Rule status `error`, not `passed`, exit 1 | R-024 |
| T-023 | Overlapping boundaries | Given #1 `from = "my-*"`, `deny = ["my-infra"]` and #2 `from = "my-domain"`, `deny = ["my-infra"]`, with the violation, when check runs | Exactly one diagnostic, which cites #1. Exit 1 | R-025, R-026 |
| T-024 | Same crate in two sections | Given `my-infra` in both `[dependencies]` and `[build-dependencies]` of `my-domain`, when check runs | Two diagnostics (normal, build), each with its own line. Exit 1 | R-025 |
| T-025 | Citation depends on kind | Given #1 `from = "my-domain"`, `deny = ["my-infra"]` (no `include-dev`) and #2 `from = "my-*"`, `deny = ["my-infra"]`, `include-dev = true`, with `my-infra` only in `[dev-dependencies]` of `my-domain`, when check runs | Exactly one diagnostic, which cites #2. Exit 1 | R-026 |
| T-026 | Location | Given the violation fixture, run on Linux and Windows | `location.file == "crates/my-domain/Cargo.toml"` and `location.line == 8` on both | R-027, R-028 |
| T-027 | Member manifest path | Given the violation fixture, run with `--manifest-path <fixture>/crates/my-domain/Cargo.toml` | `location.file == "crates/my-domain/Cargo.toml"` (relative to `workspace_root`). Exit 1 | R-027 |
| T-028 | Table and target forms | Given (a) `[dependencies.my-infra]` with its header on line 10, (b) `my-infra` under `[target.'cfg(unix)'.dependencies]` on line 14, run on Linux, when check runs | (a) `line == 10`, help names `[dependencies]`. (b) `line == 14`, help names `[target.'cfg(unix)'.dependencies]` | R-028 |
| T-029 | Message and help content | Given the T-010 rename under `[target.'cfg(unix)'.dependencies]`, with `reason = "No I/O in domain."`, when check runs | The message contains `my-domain`, `my-infra`, `normal`, `infra`, `cfg(unix)`, `#1`, `from = "my-domain"`, `deny entry "my-infra"` and `Reason: No I/O in domain.`. Help contains `Remove`, `policy change` and `own review` | R-029, R-030 |
| T-030 | Stale boundary | Given `from = "my-dommain"` (typo) in a workspace with no such crate, when check runs | One diagnostic located at `foundry.toml` on the boundary's header line, saying it matches no workspace crate. Exit 1 | R-031 |
| T-031 | Deterministic order | Given five violations across three crates (including one without a line, one with a target, and names that differ only in `-`/`_`) plus one stale boundary, run check twice with members listed in different orders in the root `Cargo.toml` | Both outputs are byte-identical and follow the Section 3.2 order | R-032 |
| T-032 | No boundaries | Given `[rules] "arch.crate-dependency" = "deny"` and no boundaries, when check runs | Passed with the note `no architecture boundaries configured`, exit 0 | R-033, R-034 |
| T-033 | No metadata call (unit) | Given no boundaries and a metadata source that fails the test if called, when the rule runs | Passed. The metadata source was not called | R-035 |
| T-034 | Default and warn level | Given the violation with the rule not listed in `[rules]`, then with it set to `"warn"`, when check runs | First: level `deny`, exit 1. Second: level `warn`, exit 0, diagnostic still reported | R-036 |
| T-035 | Exception on a manifest | Given the violation in `crates/legacy/Cargo.toml` and `[[exceptions]] rule = "arch.crate-dependency", path = "crates/legacy/Cargo.toml", reason = "Tracked in #12"`, when check runs | The diagnostic is reported as excepted with the reason. Rule passed, exit 0 | R-037 |
| T-036 | Exception on a stale boundary | Given the T-030 stale boundary and `[[exceptions]] rule = "arch.crate-dependency", path = "foundry.toml", reason = "Crate being added in #20"`, when check runs | The stale diagnostic is reported as excepted. Rule passed, exit 0 | R-037 |
| T-037 | Exception covers later violations | Given T-035, then `crates/legacy/Cargo.toml` also gains `my-api-http` with `deny = ["my-infra", "my-api-*"]`, when check runs | Two diagnostics, both excepted with the reason. Rule passed, exit 0. This documents the known bypass in Section 3.5 | R-037 |
| T-038 | Explain | Run `cargo foundry explain arch.crate-dependency` | Exit 0. The output names `from`, `deny`, `include-dev`, `reason`, `*`, the checked kinds, the "not checked" list, the known bypasses and an example `[[architecture.boundaries]]` block | R-038 |

**Gap check (not a rule test).** Before acceptance, run the T-010 (rename), T-013 (build dependency), T-007 (glob family) and T-030 (stale name) fixtures through a well-configured cargo-deny `bans` setup, and record what it catches. See Section 8.

## 6. FAQ

**Q: Why not check transitive dependencies?**

A: A direct check matches a line in `Cargo.toml` that the author can remove, so the fix is always clear. A transitive check needs the resolved graph (features, platforms) and raises the question of which edge to blame. It is a likely next step (Section 7). Until then, use globs in `from`.

**Q: Why can `deny` name third-party crates? Isn't that cargo-deny's job?**

A: "The domain must not use `sqlx`" is an architecture rule about one layer, not a ban for the whole project. cargo-deny remains the right tool for bans that apply to the whole graph.

**Q: Why are dev-dependencies excluded by default?**

A: Tests often need fixtures or adapters from other layers, and dev-dependencies are not part of the shipped crate. Set `include-dev = true` on a boundary when test code must respect it too.

**Q: Why report optional dependencies that are not enabled?**

A: A declared optional dependency is one feature flag away from being built. Checking it keeps the result the same on every machine (R-017).

**Q: How is an intentional new dependency approved?**

A: Change the boundary, or add an exception with a reason, in `foundry.toml`. `integrity.policy-weakening` reports that change, and CODEOWNERS on `foundry.toml` makes it a separate, visible review (principle 8). Section 3.5 lists which boundary edits it reports.

**Q: Why ignore case and treat `-` and `_` as equal?**

A: People write the same crate as `my-infra`, `my_infra` or `My-Infra`, and crates.io treats these as one name. If a pattern did not match because of spelling, a boundary would miss a violation. Matching too much is safer here than matching too little.

## 7. Open Questions

- Should exceptions for this rule be able to match a single dependency (for example `dependency = "my-infra"`), so an exception does not cover later violations in the same crate? This needs a DES-0001 change. — DES-0001 authors
- Does DES-0001 load `foundry.toml` from the same directory as cargo metadata's `workspace_root`, including when `--manifest-path` points at a member? If not, the two need to be aligned. — DES-0001 authors
- Should the policy-weakening design also report `include-dev` changed from `true` to `false`? — policy-weakening authors
- Should there be an opt-in transitive mode (for example `transitive = true`), and should it use the resolved graph? — maintainers
- Should allow-list boundaries (`allow = [...]`) be added, and how would third-party crates be handled? — maintainers
- Should an exact `deny` entry (no `*`) that matches neither a workspace member nor any declared dependency raise a warning, to catch renamed denied crates? — maintainers
- Should diagnostics carry structured fields (crate, dependency, kind, boundary number) for agents, in addition to the text message? This needs a DES-0001 change. — DES-0001 authors
- Should stale-boundary diagnostics have their own level, apart from the rule's level? — maintainers

## 8. Decision (Required)

- **Outcome:**
- **Date:**
- **Decided by:**
- **Rationale:**
- **Conditions / follow-ups:**
  - Run the Section 5 gap check against cargo-deny `bans` and record the results. If cargo-deny covers these cases well, drop or narrow this rule.
  - Confirm the DES-0001 root discovery question in Section 7.
