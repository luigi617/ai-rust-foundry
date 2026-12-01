# AI-Rust-Foundry — Project Charter

> Make your Rust codebase AI-native by design — easy to understand, safe to change, and built to last.

## 1. Why this project exists

Every change an AI agent makes becomes the starting point for the next one. Tests can keep
passing while the code slowly gets worse: layers start to depend on each other, the same
thing gets done in different ways, and decisions and promises to users are never written
down. The knowledge that stops this (what is on purpose, where code belongs, what must not
change) usually lives in people's heads or in written instructions that agents do not
always follow.

Agents often miss a project's unwritten rules, change more than they were asked to,
solve the same problem in a new way each time, and sometimes make a failing check pass
by weakening it instead of fixing the code. Nobody yet knows which practices help most,
and finding out is part of this project.

## 2. Vision

**Rust codebases that stay easy to understand and safe to change, no matter how many
people or AI agents work on them. Every change leaves the code at least as easy to work
with as it was before.**

## 3. Mission

**Build an open-source Rust tool that keeps a project's engineering rules intact as the
code changes, and show with repeatable tests that it works.**

AI-Rust-Foundry lets a project:

1. **Write down** its rules once, in one small config file (optional; sensible defaults
   apply without it): which parts may depend on
   which, what must stay compatible, safety and dependency rules, and allowed exceptions.
2. **Check** those rules the same way every time, on a laptop and in CI, using the Rust
   toolchain and existing tools wherever possible.
3. **Explain** every problem clearly, so any person or AI agent knows how to fix it.
4. **Keep** the knowledge future contributors need: decisions, promises and the reasons
   behind them.
5. **Measure** whether all of this really makes later work better, and share the results.

## 4. What an AI-native repository looks like

| Quality | What it means | How AI-Rust-Foundry helps |
|---|---|---|
| **Easy to understand** | Contributors quickly find the right code, its interfaces and its hidden rules. | Clear owners and boundaries; short, project-specific notes, given only when needed. |
| **Safe to change** | Everyday changes do not break the project's rules. | Dependency and architecture checks, protected quality gates, reviewed exceptions. |
| **Easy to check** | Contributors can reproduce bugs and check every rule. | Checks that give the same result every time, compatibility checks, clear error messages. |
| **Knowledge is kept** | Important knowledge is not lost between sessions or people. | Decision records, written promises, notes on major changes. |

These qualities matter more than the number of checks or files AI-Rust-Foundry creates.

## 5. Goals

| ID | Goal | How we know it is met |
|---|---|---|
| G1 | **Keep the rules intact.** Stop changes that quietly break the architecture, promises or quality gates, including an agent weakening a check so it passes. | Planted mistakes are caught with clear messages; valid exceptions are still possible after review. |
| G2 | **One command to check everything.** A check that did not run is never shown as passed. | Local and CI results match; skipped checks are visible. |
| G3 | **Clear feedback.** Every problem says what is wrong, why it matters and how to fix it, for both people and tools. | Agents usually fix problems without human help. |
| G4 | **Only the notes that help.** Give contributors only the project knowledge they cannot work out themselves, when they need it. | Notes improve results without raising cost much; notes that do not help are removed. |
| G5 | **Works with existing projects.** Add it step by step, without rewriting the project or overwriting its settings. | A real project can run it with no setup and keeps using it. |
| G6 | **Prove it helps.** Show, compared with existing tools set up well, that AI-Rust-Foundry makes later tasks succeed more often, breaks fewer promises or saves review time. | Published results that others can repeat, including results that show no benefit. |

## 6. Principles

Every design must follow these. A design that breaks one must say so and explain why.

1. **Check what can be checked. Write down what cannot. Automate repeated work. Make
   exceptions visible.**
2. **Code first, instructions second.** Use Rust's types, visibility and crate boundaries
   before written rules. A type that only holds valid input beats a comment asking people
   to validate.
3. **Same result every time.** Required checks give the same result for the same code and
   config.
4. **Use existing tools.** Use Clippy, rustfmt, cargo-deny, cargo-semver-checks and other
   proven tools. Build something new only when there is a real gap.
5. **Works with any agent.** Use open formats such as `AGENTS.md` and Agent Skills, not
   formats tied to one vendor.
6. **Same rules for everyone.** People and AI agents follow the same rules.
7. **Short notes only.** Never write general summaries or repeat what the code or compiler
   already says. Fewer, more precise notes are better.
8. **Rule changes get their own review.** Changing a check, a level or an exception is reviewed
   apart from normal work and can never happen quietly.
9. **Visible exceptions.** Every exception has a clear scope and a reason, and anyone can
   see it.
10. **Adopt step by step.** A project can run with no config at all, then adjust levels
    and add exceptions over time.
11. **No false promises.** Passing checks does not prove code is correct, secure or easy
    to maintain. Say what AI-Rust-Foundry cannot check.
12. **Proof over opinion.** Defaults and rules stay only if they are shown to help.
13. **Design before code.** Every change follows the [design process](design/README.md).

## 7. Scope

### What AI-Rust-Foundry is

- A **rules-as-code tool** for Rust repositories: one config file, a `cargo` command and
  CI support.
- A way to **run existing Rust tools together** under one set of rules.
- A **research project** to find out which practices make AI-assisted work on code
  measurably better.

### What AI-Rust-Foundry is not

- Not a coding agent, a prompt collection or a project template.
- Not a replacement for Cargo, Clippy, rustfmt, test frameworks or release tools.
- Not a CI service or hosted product, unless real users ask for one.
- Not a promise of bug-free or secure code.
- Not a required architecture, size limit or large set of documents.
- Not, for now, for other languages. Rust comes first and must be excellent.

## 8. Who it is for

| Who | Priority | What they need |
|---|---|---|
| Developers and small teams who **choose to use AI agents** on long-lived Rust projects | First | Keep architecture and promises intact while agents make many changes. |
| Maintainers of public Rust libraries | Second | Protect public APIs and the quality of contributions. |
| Companies with many Rust repositories | Later | The same rules across all repositories, with a record of who changed what. |

Small scripts and toy projects are not the target. AI-Rust-Foundry must save more work than it adds.

## 9. How we know it is working

The project grows only while the evidence supports it:

- **A real gap.** Trying existing tools side by side shows common problems they do not
  solve well. If they do solve them, helping improve those tools counts as success.
- **Real use.** Other Rust projects keep AI-Rust-Foundry in CI for weeks of real work, and it
  rarely blocks valid changes.
- **Real benefit.** Tests over many changes in a row show more tasks done right, fewer
  broken promises or less review time than the same setup with existing tools.

GitHub stars, survey numbers and excitement do not replace continued use and measured results.
