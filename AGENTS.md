# AGENTS.md

AI-Rust-Foundry: a Cargo tool (`cargo foundry`) that checks a Rust workspace against the
project rules in `foundry.toml`.

## Layout

- `crates/foundry-core`: config, rules, check engine, output.
- `crates/cargo-foundry`: the CLI. End-to-end tests are in `tests/it/`.
- `docs/design/`: merged designs (`DES-NNNN`). Process: `docs/design/README.md`.
- `docs/templates/design.md`: the design template.

## Rules

- **Design first.** Do not implement anything without a merged design in `docs/design/`.
  Follow its rules (`R-NNN`) and tests (`T-NNN`). Cite it in the PR: `Implements DES-0002`.
- **Writing a design:** use the `write-design` skill (`.claude/skills/write-design/SKILL.md`).
- **Do only the task.** No unrelated edits, refactors or new dependencies.
- **Never weaken a check to pass.** Do not delete or skip tests, add `#[allow]`, lower
  levels in `foundry.toml`, or edit CI. Fix the code, or stop and ask.
- **Plain language** in docs, messages and comments: short sentences, common words.

## Before every commit

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

These are the CI checks. All must pass.

## Git

- Fetch, then branch from `origin/main`. One change per PR, targeting `main`.
- A design PR contains only the design file.
