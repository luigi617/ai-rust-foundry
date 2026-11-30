# ai-rust-foundry

Make your Rust codebase AI-native by design — easy to understand, safe to change, and built to last.

AI-Native Rust Foundry is an open-source, Rust-native framework that preserves engineering
intent across changes: declare architecture, contracts and policies once, enforce them
deterministically, and give every human or AI contributor actionable feedback.

- [Project charter](docs/charter.md): vision, mission, goals and principles.

## Usage

Install the `cargo foundry` command from a checkout of this repository:

```sh
cargo install --path crates/cargo-foundry
```

Then, in your Cargo workspace:

```sh
cargo foundry init              # write a starter foundry.toml at the workspace root
cargo foundry check             # run every enabled rule; exits 1 if a `deny` rule fails
cargo foundry explain tool.fmt  # explain a rule and how to fix its findings
```

`check --format json` prints one JSON document for tools and agents. In CI, check out
with full history (for example `fetch-depth: 0`) so that the `base` ref of
`integrity.policy-weakening` exists. This repository runs Foundry on itself; see
[`foundry.toml`](foundry.toml) and [`.github/workflows/ci.yml`](.github/workflows/ci.yml).
