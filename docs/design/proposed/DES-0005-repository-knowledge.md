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

Projects keep knowledge for agents in instruction files (`AGENTS.md`, `CLAUDE.md`) and in
decision records. This design adds rules that keep this knowledge correct. It builds on
[DES-0001](../accepted/DES-0001-cli-config-and-check-model.md). Studies and reports show:

| Problem | Evidence | Here |
|---|---|---|
| Instruction files cut | Codex silently cuts `AGENTS.md` at 32 KiB, its default `project_doc_max_bytes` ([openai/codex #13386](https://github.com/openai/codex/issues/13386), read in full, still open on 2026-12-01). | `knowledge.instruction-size` |
| Instruction files stale | 23% of 356 repos had stale code references ([2606.09090](https://arxiv.org/abs/2606.09090), abstract only). | `knowledge.instruction-refs` |
| Instruction edits not reviewed; files ignored | Over 70% of edits get no real review ([2611.18582](https://arxiv.org/abs/2611.18582), abstract only). Many user reports of ignored files ([claude-code #2544](https://github.com/anthropics/claude-code/issues/2544)). | Non-goals |
| Code cites decisions that no longer hold | No source. This repository cites DES rules in code; the rule is dogfooding. | `knowledge.decision-refs` |
| Large changes | Large agent PRs are rejected more often ([Ehsani et al. 2026](https://arxiv.org/abs/2601.15195), measured). PR size and review time rose ([Faros AI](https://www.faros.ai/blog/ai-software-engineering), vendor). | `knowledge.change-size` |

**Counterevidence.** Context files mostly did not raise success and raised cost by over
20% ([Gloaguen et al. 2026](https://arxiv.org/abs/2602.11988), read in full); another study
found `AGENTS.md` cut runtime by 28.6% ([2601.20404](https://arxiv.org/abs/2601.20404),
abstract only). So Foundry does not judge or add context; it checks only that named paths
exist and that `AGENTS.md` fits. The two `deny` defaults rest on one issue and one
abstract; they are `deny` because the checks are cheap and give few false alarms.

## 2. Problem Definition (Required)

- **Stale instructions.** Instruction files name renamed or deleted paths and packages.
- **Cut instructions.** Codex drops `AGENTS.md` text past its budget with no warning.
- **Broken links to decisions.** Code cites `DES-0001 R-014`; the design is later renamed,
  denied or superseded, and the citation points nowhere or to an old rule.
- **Large changes.** Slow to review and rejected more often.

### 2.1 Goals (Required)

- Every path and package an instruction file names, in the forms in Section 3.2, exists.
- Codex does not silently drop part of `AGENTS.md` at the default budget.
- Every design and rule a code comment cites exists, and the design is `Accepted`.
- A project can opt in to a change-size limit.

### 2.2 Non-goals

- Generating, summarizing or judging context. It costs more and does not help; judging is
  not deterministic.
- Making agents follow instructions. That happens in the agent session, not the repository.
  A rule that matters belongs in `foundry.toml`.
- Size budgets for `CLAUDE.md` and Copilot files. No source gives one.
- Requiring decision records for any code. Foundry does not require a set of documents.
- Review of instruction-file edits. No design covers it (DES-0003 also excludes it); a check
  cannot judge an edit. Use CODEOWNERS on these files.
- Unrelated edits. A check cannot know the task.
- Who wrote the code, license, sign-off (DCO), AI disclosure. Legal or project
  policy, not checkable.

## 3. Solution (Required)

### 3.1 Overview

| Rule | Checks | Default |
|---|---|---|
| `knowledge.instruction-refs` | Paths, imports and packages named in instruction files exist. | `deny` |
| `knowledge.instruction-size` | `AGENTS.md` files Codex loads together fit in a byte budget. | `deny` |
| `knowledge.decision-refs` | Designs and rules cited in `.rs` comments exist and are `Accepted`. | `warn` |
| `knowledge.change-size` | Lines changed since the merge base stay under a limit. | `allow` |

### 3.2 Detailed design (Required)

#### Instruction files

Instruction files are `AGENTS.md` and `CLAUDE.md` in any folder, and
`.github/copilot-instructions.md`. Files come from `git ls-files --cached --others
--exclude-standard`, so git ignore rules apply; `target` is always skipped. Without git or
a repository, the rules walk the folder, skip `.git` and `target`, and add a note.

#### `knowledge.instruction-refs`

No parameters. In each instruction file, a reference is:

| Kind | Example | Resolved from |
|---|---|---|
| Relative Markdown link or image | `[guide](docs/guide.md#setup)` | the file's folder |
| Import in `CLAUDE.md` | `@docs/rules.md` | the file's folder |
| Path in an inline code span | `` `crates/core/src/lib.rs` `` | the root, then the file's folder |
| Package in a `cargo` command | `` `cargo test -p foundry-core` `` | workspace members and `Cargo.lock` |

- Links: URLs (`scheme:`), anchor-only links (`#x`) and `~` paths are skipped. A
  `#fragment` is removed first.
- An import is `@` at the start of a line or after a space, followed by text that contains
  `/` or ends in `.md`, outside code spans and fenced blocks. So `@team` is not an import.
- A code span is a path only if it has no spaces, contains `/`, has no `*?[{<` or `://`,
  and its first segment exists in the root or the file's folder (so not `origin/main`).
- A `cargo` command is a code span, or a line in a fenced block, that starts with
  `cargo ` or `$ cargo `. Package forms: `-p NAME`, `-pNAME`, `--package NAME`,
  `--package=NAME`. For a spec (`foo@1.2.0`, `foo:1.2.0`) only the name is checked. Globs
  and URL specs are skipped.
- A name is known when it is a workspace member (`cargo metadata --format-version 1
  --no-deps`, cargo as in DES-0001 R-002) or in `Cargo.lock`, so `cargo update -p serde`
  passes. Without `Cargo.lock`, packages are not checked, and a note says so.
- Each missing target is one problem, at its file and line. Limits in `explain`: a path
  whose first folder was renamed or deleted, and paths in fenced blocks, are not checked.

#### `knowledge.instruction-size`

Parameter `max-bytes` (integer, default `32768`, the Codex default). Codex joins the
`AGENTS.md` files from the git root down to the folder it works in, and cuts the result at
its budget; `AGENTS.override.md` replaces `AGENTS.md` in its folder. A chain is one of
these files plus the matching file in each parent folder, up to the git root (the
workspace root without a repository). Only chains that end at a file with no `AGENTS.md`
below it are checked. Each one over `max-bytes` is one problem at its last file, listing
each file and size. `CLAUDE.md`, Copilot files and fallback names set in Codex config are
not counted.

#### `knowledge.decision-refs`

Parameters `design-dir` (string, default `docs/design`) and `id-prefix` (string,
default `DES`).
- Only comments in `.rs` files are read (`//`, `/* */`, doc comments). A citation is
  `PREFIX-NNNN` with no letter, digit or `-` next to it, optionally followed by `R-NNN`
  items separated by `, ` (`DES-0001 R-008, R-009`). Each item is checked.
- The design is the one `PREFIX-NNNN-*.md` file under `design-dir`. None or several is a problem.
- `R-NNN` must be the first cell of a table row (`| R-NNN |`) in that file or in a design
  listed in its `Amended by`. A row marked `Removed by` is a problem.
- The design's `Status` must be `Accepted`. For `Superseded`, help names `Superseded by`.
- If `design-dir` does not exist, the rule adds a note. Limits in `explain`: a bare `R-NNN`
  is not checked; a `Modified` rule still passes.

#### `knowledge.change-size`

Parameters `max-lines` (integer, default `400`) and `base` (string, default
`origin/main`, as in DES-0003 and DES-0004).
- Counts added plus deleted lines from `git diff --numstat $(git merge-base <base> HEAD)`,
  plus all lines of untracked, not ignored files (as DES-0003 R-001). Skips binary files,
  `-diff` files (`.gitattributes`) and `Cargo.lock`.
- Over `max-lines`: one problem with no file (it cannot be excepted), giving the count and
  the five largest files.
- Default `allow`: Foundry imposes no size limit. `400` is a common review guideline, not a measured limit.

#### Errors and dependencies

The result is `error`, with help, for: an integer parameter below 1, a blank string
parameter, a failed `cargo metadata`, and, for `knowledge.change-size`, missing git, no
repository, or a `base` with no merge base (help: "`git fetch origin main`, or
`fetch-depth: 0` in CI, or set `base`"). At `warn` this does not fail the run (Open question 2).

New dependencies in `foundry-core`: a Markdown parser (`pulldown-cmark`) and a small Rust
comment scanner. Git runs as a read-only command, as in DES-0003.

### 3.3 Rules (Required)

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | The knowledge rules MUST read exactly the files listed under "Instruction files" in Section 3.2, and MUST add a note when they walk the folder without git. | Same set on every machine. | T-001 |
| R-002 | `knowledge.instruction-refs` MUST report each link, import or path span whose target does not exist or is outside the root, at its file and line. | Stale paths mislead agents. | T-002 |
| R-003 | `knowledge.instruction-refs` MUST NOT report URLs, anchor-only links, `~` paths, globs, `@` words that are not imports, or code spans that fail the path test. | Few false alarms, or the rule gets turned off. | T-003 |
| R-004 | `knowledge.instruction-refs` MUST report each package name, in any of the four forms, that is neither a workspace member nor in `Cargo.lock`. | Renamed packages are common and cheap to detect. | T-004 |
| R-005 | `knowledge.instruction-size` MUST report, at its last file, each chain (Section 3.2) whose total bytes exceed `max-bytes`. | Text past the budget is silently dropped. | T-005 |
| R-006 | `knowledge.decision-refs` MUST report a citation in a comment whose design file is missing or not unique, or whose `R-NNN` is not a rule row in it or its amendments, or is marked `Removed by`. | Code must point to a real reason. | T-006 |
| R-007 | `knowledge.decision-refs` MUST report a citation of a design whose `Status` is not `Accepted`. Help SHOULD name the design in `Superseded by` when it is set. | Old or unaccepted reasons are not in force. | T-007 |
| R-008 | `knowledge.change-size` MUST count added plus deleted lines from the merge base, including untracked, not ignored files, and skipping binary, `-diff` and `Cargo.lock` files. | Same meaning of "the change" as DES-0003. | T-008 |
| R-009 | `knowledge.change-size` MUST report one problem with no file when the count exceeds `max-lines`. | A project-wide signal that cannot be excepted by path. | T-008 |
| R-010 | A knowledge rule MUST be `error` in each case under "Errors and dependencies" in Section 3.2. | Unfinished never passes. | T-009, T-010 |
| R-011 | Default levels MUST be as in Section 3.1. | Predictable. | T-011 |
| R-012 | The knowledge rules MUST NOT change the workspace, the index or git refs. | Checks only check. | T-012 |

### 3.4 Compatibility and migration

- New rules; no change to existing config, DES-0001, the CLI or the `Rule` API.
- Two rules default to `deny`, so upgrading can fail CI on stale references. Set them to
  `warn` while fixing.
- **Deviation from DES-0001.** DES-0001 3.4 says new rules default to `deny`.
  `knowledge.decision-refs` defaults to `warn` (no evidence) and `knowledge.change-size`
  to `allow` (Foundry imposes no required size limit). This is a statement there, not
  a rule, so no amendment is needed.

### 3.5 Security and risk

| Risk | Mitigation |
|---|---|
| False alarms on code spans that are not paths. | Narrow path test (R-003); exceptions by file. |
| Passing is taken as "instructions are good". | `explain` says the rules check only that names exist and sizes fit, not content. |
| Work split into many small changes to stay under the limit. | It is a review signal, not a gate; the rule is off by default. |

## 4. Alternatives Considered (Required)

### 4.1 Do nothing

- **Why rejected:** Most instruction-file changes get no real review, and truncation is silent.

### 4.2 Use an existing tool: Markdown link checkers (`lychee --offline`, `markdown-link-check`)

- **Pros:** Mature; also checks external URLs.
- **Cons:** Only links: no paths in code spans, packages, size or decisions. Own output.
- **Why rejected:** It covers the easiest part only. Projects can still run it for URLs.

### 4.3 Use an existing tool: PR size labelers and bots

- **Why rejected:** They run only on the host (no local run) and use their own result
  format. Projects can still use them for labels.

### 4.4 Generate `AGENTS.md`, or ask an LLM whether it is current

- **Why rejected:** Generated context raised cost and did not help ([Gloaguen et al.](https://arxiv.org/abs/2602.11988)).
  An LLM verdict is not the same every time; a required check must be.

## 5. Testing (Required)

Tests run the binary in a temporary Cargo workspace with git. Each sets only the rule
under test to `deny`, unless stated otherwise.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | File discovery | Instruction files at root, in `crates/a/`, `.github/`, `target/`, a `.gitignore`d folder and a `.git/info/exclude`d folder. Then the same tree with no repository. | First: only root, `crates/a` and `.github` files, in path order. Second: all but `target`, plus a note. | R-001 |
| T-002 | Stale paths | `AGENTS.md` with a broken link, a broken `CLAUDE.md` import, a missing path span, a link to `../outside.md`, and one valid of each. | Four problems with file and line; valid ones not reported. | R-002 |
| T-003 | Not paths | URL, `#anchor`, `~/x`, `` `src/*.rs` ``, `` `origin/main` ``, `` `a b/c` ``, and `@team` in `CLAUDE.md`. | No problems. | R-003 |
| T-004 | Packages | `cargo test -p foundry-core`, `cargo update -p serde` (in `Cargo.lock`), `-p 'foundry-*'`, `-pfoundry-core@0.1.0`, `--package gone`, `--package=gone`, inline and in a fenced block. | One problem per `gone` use (four). | R-004 |
| T-005 | Size chain | `max-bytes` 32768. (a) Root `AGENTS.md` 20 KiB, `crates/a/AGENTS.md` 15 KiB. (b) Same, `max-bytes` 40000. (c) Root 40 KiB, `crates/a` 1 KiB. (d) `CLAUDE.md` 40 KiB. | (a) One problem at `crates/a/AGENTS.md` listing both. (b) Pass. (c) One problem at `crates/a/AGENTS.md`. (d) Pass. | R-005 |
| T-006 | Missing decision | Comments cite `DES-9999`, `DES-0001 R-999`, `DES-0001 R-001, R-998`, an ID with two files, and a row marked `Removed by`. Also `"DES-9999"` in a string, `XDES-0001`, and a rule added by an amendment. | Five problems. The string, `XDES-0001`, `R-001` and the added rule pass. | R-006 |
| T-007 | Not in force | Cite a `Proposed`, a `Denied` and a `Superseded` design. | Three problems; help names the new design. | R-007 |
| T-008 | Change size | Commit base; change 200 lines, add an untracked 100-line file, a binary file, a `-diff` file and `Cargo.lock` lines; `max-lines` 250. | One problem with no file, count 300. Adding an exception with `path = "**"` does not change the result: still `failed`. | R-008, R-009 |
| T-009 | Base errors | `base = "nope"`; shallow clone; no repository; `git` missing from `PATH`. | Each `error`, help names `base` and fetching; exit 1. | R-010 |
| T-010 | Other errors | `max-bytes = 0`; blank `design-dir`; failing `cargo metadata`. Then `max-bytes = 0` at `warn`. | Each `error` with a reason, exit 1. At `warn`: `error` shown, exit 0. | R-010 |
| T-011 | Defaults | No `foundry.toml`. | Two rules at `deny`, `knowledge.decision-refs` at `warn`, `knowledge.change-size` listed as disabled. | R-011 |
| T-012 | Read only | Hash the workspace, index and refs before and after a run of all four rules. | Same hashes. | R-012 |

## 6. Open Questions

1. Should `base` be one shared setting (a top-level key or `check --base`) here and in
   DES-0003 (questions 2, 3) and DES-0004 (question 1)? One DES-0001 amendment for all. — maintainers
2. DES-0001 parameters have no value ranges and cannot be lists. So `max-bytes = 0` is a
   rule `error`, not a config error (exit 2), and does not block at `warn`; and file names
   are fixed. Add both in one DES-0001 amendment, shared with DES-0002 and DES-0003
   question 3? — maintainers
3. Should `GEMINI.md` and other vendor files be included by default? — maintainers

## 7. Decision (Required)

- **Outcome:**
- **Date:**
- **Decided by:**
- **Rationale:**
- **Conditions / follow-ups:**
