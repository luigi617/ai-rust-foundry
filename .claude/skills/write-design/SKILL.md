---
name: write-design
description: Write or revise a design proposal (DES-NNNN) in docs/design/. Use when asked to propose, draft, revise or shorten a design. Makes the design follow the project's design rules and easy for people to read.
---

# Write a design

A design is read by a person who must decide: merge the PR (accept) or close it (deny). Write only what that person needs, in words they read once and understand.

## Process

1. Read `docs/design/README.md`, `docs/templates/design.md` and the designs in `docs/design/`. `DES-0001` is the model for tone and length.
2. Fetch, then branch from `origin/main`: `design/des-NNNN-short-title`. Use the next unused number, counting open design PRs too.
3. Copy the template to `docs/design/DES-NNNN-short-title.md`. Keep every **(Required)** section. Delete the instruction block, guidance quotes and unused optional sections.
4. Header: Author(s) `AI-Rust-Foundry maintainers`, today's date, other fields `—`.
5. Run the checklist below, then commit `Propose DES-NNNN: Title`. The PR targets `main` and contains only the design file. The open PR is the proposal.

## Content rules

- Reference only documents inside `docs/design/`. Do not link or name the charter, research notes or other repo docs. State the fact itself, with an external source link if needed.
- Never reference a design with a higher number than this one. Something left for later is a non-goal or an open question, with no design ID.
- Build on merged designs. If one must change, say so as an open question (it needs an amendment); do not restate or contradict it.
- Rules: one requirement per row, `R-001`, `R-002`, …. Use MUST, MUST NOT, SHOULD, MAY in capitals only for requirements. Each SHOULD says when it is OK not to.
- Every MUST and MUST NOT rule has at least one test (`T-001`, …) in Section 5, including a case that must fail.
- Evidence: say how strong it is. Do not claim more than the source shows.
- Alternatives: include "use an existing tool" and "do nothing", each with why it was rejected.
- Scope: the smallest design that solves the problem. No flag or option for something CI or an existing tool already does. Everything else goes in Non-goals, one line each, with the reason.

## Writing rules

The reader should never have to read a sentence twice.

- **Short sentences.** One idea per sentence. Under about 20 words.
- **Common words.** "use" not "utilize", "check" not "validate against", "indirect" not "transitive", "start" not "initiate". If a technical term is needed, explain it the first time.
- **One name per thing.** Pick a word and use it everywhere. Do not switch between "rule", "check" and "lint" for the same thing.
- **Lead with the point.** First sentence of a section says what it decides. Details come after.
- **Concrete.** Show a short example (config, output) instead of describing it. Use numbers, not "some" or "often".
- **Say why.** Each decision has a reason a reader can check. One line is enough.
- **No filler.** Cut "note that", "it is important to", "in order to", "basically", hedges, and repeated points. Say a thing once, in the section where it belongs.
- **No private labels.** No codes from notes or chats (like "A1", "group B", "the reviewer's point"). The design must make sense on its own.
- **Lists over tables.** Use a list by default. Use a table only when the reader must compare items across the same columns, such as config keys, rules and tests. A table with one long text column should be a list. No nested parentheses; no sentence that needs a semicolon chain.
- **Length.** Shorter than DES-0001 where possible. If a section does not help the decision, delete it.

## Checklist before committing

- [ ] Every (Required) section is present; no template text is left.
- [ ] No link or mention of docs outside `docs/design/`; no higher-numbered design ID.
- [ ] Every MUST / MUST NOT has a test; every test names its rules.
- [ ] Each term means one thing and is used the same way throughout.
- [ ] Read it top to bottom as a newcomer: every sentence reads once, nothing is said twice.
- [ ] The PR diff contains only the design file.
