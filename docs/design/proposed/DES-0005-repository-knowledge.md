# DES-0005: Repository knowledge for agents

| Field | Value |
|---|---|
| Status | Proposed |
| Author(s) | AI-Native Rust Foundry maintainers |
| Created | 2026-12-01 |
| Supersedes | — |
| Superseded by | — |
| Amends | — |
| Amended by | — |

## 1. Background / Context (Required)

Projects keep knowledge in instruction files (`AGENTS.md`, `CLAUDE.md`) and decision
records. This design adds rules that keep it correct, on the base of
[DES-0001](../accepted/DES-0001-cli-config-and-check-model.md).

Evidence, from [the research](../../research/ai-repo-problems.md), section D:

| Finding | Source | Strength |
|---|---|---|
| Codex silently cut `AGENTS.md` at a 32 KiB budget. | [openai/codex #13386](https://github.com/openai/codex/issues/13386) | Issue, opened |
| Context files mostly did not raise success, and raised cost by over 20%. They help mainly for non-standard conventions. | [Gloaguen et al. 2026](https://arxiv.org/abs/2602.11988) | Study, opened |
| 23% of 356 repos had stale code references in instruction files. | [2606.09090](https://arxiv.org/abs/2606.09090) | Abstract only |
| Over 70% of instruction-file changes get no real review. | [2611.18582](https://arxiv.org/abs/2611.18582) | Abstract only |
| Agents ignore instruction files, and rules fade after summarization. | [claude-code #2544](https://github.com/anthropics/claude-code/issues/2544) | Repeated |
| Code is written faster than it is understood; the reasons get lost ("comprehension debt"). | [Gorman 2025](https://codemanship.wordpress.com/2025/09/30/comprehension-debt-the-ticking-time-bomb-of-llm-generated-code/) | Argued, not measured |
| Large agent PRs are rejected more often. PR size and review time rose. | [Ehsani et al. 2026](https://arxiv.org/abs/2601.15195); Faros AI (vendor) | Measured, partly vendor |

The evidence for stale references and for decision records is weak. The strongest
finding is that more context does not help by itself.

## 2. Problem Definition (Required)

- **Stale instructions.** Instruction files name paths and packages that were renamed or
  deleted. Agents that trust them look in the wrong place. Nothing checks them.
- **Cut instructions.** Some agents load a fixed number of bytes. The rest is dropped without
  a warning, so the last rules in a file may never be read.
- **Broken links from code to decisions.** Code cites decisions (`DES-0001 R-014`) to say
  why it is written this way. When a design is renamed, denied or superseded, the
  citation points nowhere or to an old rule.
- **Large changes.** They are slow to review and rejected more often. Nothing checks size.

### 2.1 Goals (Required)

- Every path and package an instruction file names exists.
- No agent silently drops part of the instructions because of size.
- Every decision a source file cites exists and is still in force.
- A project can opt in to a change-size limit.

### 2.2 Non-goals

- Generating or summarizing context. Evidence says it costs more and does not help.
- Making agents follow instructions. Agent behavior (see FAQ).
- Judging the quality of instruction text. Not deterministic.
- Requiring decision records for any code. Charter: not a required set of documents.
- Reviewing changes to instruction files. Covered by DES-0003 (gates changed).
- Unrelated edits and diff scope. Covered by DES-0002.
- Paths in design documents. Proposed designs name files that do not exist yet.
- Provenance, licence, DCO. Legal questions, not checkable.
- Contribution policy (AI disclosure, PR limits per person). Project policy, not code.

## 3. Solution (Required)

### 3.1 Overview

Four built-in rules, run by `cargo foundry check` like any other rule:

| Rule | Checks | Default |
|---|---|---|
| `knowledge.instruction-refs` | Paths, imports and packages named in instruction files exist. | `deny` |
| `knowledge.instruction-size` | Instruction files an agent loads fit in a byte budget. | `deny` |
| `knowledge.decision-refs` | Decision IDs cited in `.rs` files exist and are in force. | `deny` |
| `knowledge.change-size` | Lines changed since a base revision stay under a limit. | `allow` |

### 3.2 Detailed design (Required)

#### Instruction files

Instruction files are, at any depth: `AGENTS.md`, `CLAUDE.md`, and
`.github/copilot-instructions.md`. All knowledge rules skip files ignored by
`.gitignore`, and the `.git` and `target` folders. Files are read in path order.

#### `knowledge.instruction-refs`

No parameters. In each instruction file, a reference is:

| Kind | Example | Resolved from |
|---|---|---|
| Relative Markdown link or image | `[guide](docs/guide.md#setup)` | the file's folder |
| Import line in `CLAUDE.md` | `@docs/rules.md` | the file's folder |
| Path in an inline code span | `` `crates/core/src/lib.rs` `` | the root, then the file's folder |
| Package in a `cargo` command | `` `cargo test -p foundry-core` `` | workspace members |

- Links: URLs (`scheme:`), pure anchors (`#x`) and `~` paths are skipped. A `#fragment` is
  removed before the check.
- A code span is a path only if it has no spaces, contains `/`, has no `*?[{<` or `://`,
  and its first segment exists in the root or the file's folder. This keeps
  `origin/main` or `a/b` in prose from being reported.
- A `cargo` command is a code span, or a line in a fenced block, that starts with
  `cargo ` or `$ cargo `. Only `-p NAME` and `--package NAME` are checked, against
  `cargo metadata --no-deps`.
- Each missing target is one problem, at the file and line of the reference.

#### `knowledge.instruction-size`

Parameter `max-bytes` (integer, default `32768`, the Codex budget; shorter is better, so
projects can lower it).

Agents load the instruction file of the folder they work in and of each parent. For each
instruction file, the rule adds the byte sizes of the same-name files in its folder and
its parents, up to the root. A sum over `max-bytes` is one problem at the deepest file,
listing each file and its size.

#### `knowledge.decision-refs`

Parameters: `design-dir` (string, default `docs/design`) and `id-prefix` (string,
default `DES`).

- A citation is `PREFIX-NNNN` in a `.rs` file, optionally followed by ` R-NNN`.
- The design is the one file named `PREFIX-NNNN-*.md` anywhere under `design-dir`.
  None, or more than one, is a problem.
- `R-NNN` must appear as the first cell of a table row (`| R-NNN |`) in that file.
- If the file's header has `Status` `Denied` or `Superseded`, the citation is a problem.
  For `Superseded`, help names the design in `Superseded by`.
- With no citations, the rule passes. With no `design-dir`, it also adds a note.

Example for this repository: `// DES-0001 R-014` in `engine/run.rs` passes; after DES-0001
is superseded, it fails with "cite DES-00NN instead".

#### `knowledge.change-size`

Parameter `max-lines` (integer, default `400`).

- Needs `--base REV` on `check` (see Open questions). Without it, the rule is `not-run`.
- Counts added plus deleted lines (`git diff --numstat`) from `git merge-base REV HEAD`
  to the working tree. Skips binary files, `-diff` files (`.gitattributes`) and `Cargo.lock`.
- Over `max-lines`: one problem without a file, so it cannot be excepted. The message
  gives the count and the five largest files.
- Default `allow`: the charter rules out a required size limit. `400` is a common review
  guideline, not a measured threshold.

#### Parameters, errors and output

An integer parameter below 1, a blank string parameter, a missing tool (`git`, `cargo`)
or an unknown `REV` makes the rule `error`, with help. Output follows DES-0001:

```
FAIL   knowledge.instruction-refs  (deny)  1 violation
  deny: package `foundry` is not a workspace member
    --> AGENTS.md:30
    help: workspace packages: cargo-foundry, foundry-core
```

```toml
[rules]
"knowledge.instruction-size" = { level = "deny", max-bytes = 16384 }
"knowledge.change-size" = { level = "warn", max-lines = 600 }
```

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | The knowledge rules MUST find exactly the instruction files in Section 3.2, skipping `.gitignore`d files, `.git` and `target`. | Same set on every machine. | T-001 |
| R-002 | `knowledge.instruction-refs` MUST report each link, import or path span whose target does not exist or is outside the root, at its file and line. | Stale paths mislead agents. | T-002 |
| R-003 | `knowledge.instruction-refs` MUST NOT report URLs, pure anchors, `~` paths, globs, or code spans that fail the path test. | Few false alarms, or the rule gets turned off. | T-003 |
| R-004 | `knowledge.instruction-refs` MUST report each `-p`/`--package` name in a `cargo` command that is not a workspace package. | Renamed packages are common and cheap to detect. | T-004 |
| R-005 | `knowledge.instruction-size` MUST report, at the deepest file, every same-name chain whose total bytes exceed `max-bytes`. | Text past the budget is silently dropped. | T-005 |
| R-006 | `knowledge.decision-refs` MUST report a citation whose design file is missing or not unique, or whose `R-NNN` is not a rule row in it. | Code must point to a real reason. | T-006 |
| R-007 | `knowledge.decision-refs` MUST report a citation of a `Denied` or `Superseded` design, and SHOULD name the superseding design in help. | Old reasons are not in force. Fine to omit when `Superseded by` is empty. | T-007 |
| R-008 | `knowledge.change-size` MUST count added plus deleted lines against the merge base, skipping binary, `-diff` and `Cargo.lock` files, and report one problem without a file over `max-lines`. | A project-wide signal that cannot be excepted by path. | T-008 |
| R-009 | `knowledge.change-size` MUST be `not-run` when enabled and no base revision is given. | A missing base is never a pass. | T-009 |
| R-010 | A knowledge rule MUST be `error` for an invalid parameter value, a missing tool or an unknown base revision. | Unfinished never passes. | T-010 |
| R-011 | Default levels MUST be as in Section 3.1. | Predictable; size limits are opt-in. | T-011 |
| R-012 | The knowledge rules MUST NOT write to the workspace. | Checks only check. | T-012 |

### 3.4 Compatibility and migration

- New rules; no config change for existing users.
- Three rules default to `deny`, so upgrading can fail CI on stale references, as
  DES-0001 Section 3.4 allows. Set them to `warn` while fixing.
- `--base` is a new, optional flag. Old commands keep working.

### 3.5 Security and risk

| Risk | Mitigation |
|---|---|
| False alarms on code spans that are not paths. | Narrow path test (R-003); exceptions by file. |
| A reference escapes the root (`../../etc`). | Targets outside the root are reported (R-002); nothing is read from them. |
| Passing is taken as "instructions are good". | `explain` says the rules check only that names exist and sizes fit, not content. |
| Change size gamed by splitting work. | It is a review signal, not a gate on intent; the rule is opt-in. |

## 4. Alternatives Considered (Required)

### 4.1 Do nothing

- **Description:** Rely on review to catch stale or long instruction files.
- **Why rejected:** Most instruction-file changes get no real review, and truncation is silent.

### 4.2 Use an existing tool: Markdown link checkers (`lychee --offline`, `markdown-link-check`)

- **Description:** Run a link checker on instruction files.
- **Pros:** Mature; checks links well, including external URLs.
- **Cons:** Only links: no code-span paths, imports, packages, size or decisions. A
  second config and output format.
- **Why rejected:** It covers the easiest part only. Projects can still run it for URLs.

### 4.3 Use an existing tool: PR size labelers and bots

- **Description:** CI actions that label or block large PRs.
- **Why rejected:** Hosted only, no local run, a different result format.
  `knowledge.change-size` is small and opt-in.

### 4.4 Generate or judge instruction files

- **Description:** Foundry writes `AGENTS.md` from the code, or asks an LLM whether it
  is clear and current.
- **Why rejected:** Generated context raised cost and did not help (Gloaguen et al.;
  charter principle 7). An LLM verdict is not the same every time (principle 3).

## 5. Testing (Required)

Tests run the built binary in a temporary Cargo workspace with git. Each test sets only
the rule under test to `deny`, unless stated.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | File discovery | Instruction files at root, in `crates/a/`, `.github/`, `target/`, and a `.gitignore`d folder. | Only root, `crates/a` and `.github` files checked, in path order. | R-001 |
| T-002 | Stale paths | `AGENTS.md` with a broken link, a broken `CLAUDE.md` import, a missing path span, a link to `../outside.md`, and one valid of each. | Four problems with file and line; valid ones not reported. | R-002 |
| T-003 | Not paths | URL, `#anchor`, `~/x`, `` `src/*.rs` ``, `` `origin/main` ``, `` `a b/c` ``. | No problems. | R-003 |
| T-004 | Packages | `cargo test -p foundry-core` and `cargo run --package gone`, inline and in a fenced block. | One problem per `gone` use. | R-004 |
| T-005 | Size chain | Root `AGENTS.md` 20 KiB, `crates/a/AGENTS.md` 15 KiB, `max-bytes` 32768; then 40000. | First: one problem at `crates/a/AGENTS.md` listing both. Second: pass. | R-005 |
| T-006 | Missing decision | `.rs` cites `DES-0009`, `DES-0001 R-999`, and an ID with two files. | Three problems. `DES-0001 R-001` passes. | R-006 |
| T-007 | Old decision | Cite a `Denied` design and a `Superseded` one. | Two problems; help names the new design. | R-007 |
| T-008 | Change size | Commit base; change 300 lines of code, a binary file, `Cargo.lock`; `--base`, `max-lines` 250. | One problem without file, count 300. With an exception `path = "**"`: still failed. | R-008 |
| T-009 | No base | Enable `knowledge.change-size`; run without `--base`. | `not-run`; overall `incomplete`. | R-009 |
| T-010 | Errors | `max-bytes = 0`; blank `design-dir`; `git` missing from `PATH`; `--base nope`. | Each `error` with a reason; exit 1. | R-010 |
| T-011 | Defaults | No `foundry.toml`. | Three rules run at `deny`; `knowledge.change-size` listed as disabled. | R-011 |
| T-012 | Read only | Hash the workspace before and after a run of all four rules. | Same hash. | R-012 |

## 6. FAQ

**Q: Why not check that agents follow the instructions?**

A: That happens inside the agent session, not in the repository. A rule that matters
belongs in `foundry.toml` as a check, not only in instruction text.

## 7. Open Questions

- `--base REV` is a new `check` flag, so DES-0001 needs an amendment. DES-0003 also
  needs a base revision; one shared amendment should define it. — maintainers
- DES-0001 `not-run` has no reason, so users cannot see that `--base` is missing. Add
  one in the same amendment? — maintainers
- DES-0001 parameters cannot be lists, so instruction file names are fixed. Add list
  parameters later? — maintainers
- Should `GEMINI.md` and other vendor files be included by default? — maintainers

## 8. Decision (Required)

- **Outcome:**
- **Date:**
- **Decided by:**
- **Rationale:**
- **Conditions / follow-ups:**
