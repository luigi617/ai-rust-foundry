# Design Process

No implementation, by humans or AI, may begin until its design is **accepted**.

| Folder | Meaning |
|---|---|
| [`proposed/`](proposed/) | Under review. Not to be implemented yet. |
| [`accepted/`](accepted/) | Approved. Implementation must follow its rules. |
| [`denied/`](denied/) | Rejected. Kept as a record of the decision. |

## Steps

1. **Propose.** Copy [`../templates/design.md`](../templates/design.md) to
   `proposed/DES-NNNN-short-title.md`, using the next unused number, write the proposal, and open a PR containing only the design.
2. **Review.** Reviewers comment on the PR; the author revises in place.
3. **Decide.** The decision maker completes the **Decision** section, sets **Status** to `Accepted` or `Denied`, and move the file to `accepted/` or `denied/`.
4. **Implement.** Implementation PRs cite the design (`Implements DES-0001`) and satisfy its rules and tests.

## Changing an accepted design

Accepted designs are never rewritten; only typo and link fixes are made directly.
Any other change is a new design that goes through the same steps:

| Change | Use | New design sets | Original gets |
|---|---|---|---|
| Part of the design | Amendment | `Amends` | `Amended by` |
| The core solution, or most of it | Supersede | `Supersedes` | `Superseded by`, Status `Superseded` |

`Amended by` and `Supersedes` are comma-separated lists of design IDs, newest first: a new ID is prepended, for example `Amended by: DES-0009, DES-0007`. On the other hand, `Amends` and `Superseded by` always hold exactly one ID: an amendment changes one design (to change several, write one amendment per design), and a design is replaced only once.

### Amendments

- Cover only what changes. Rules list only changed rules, each prefixed with its design and marked **Added**, **Modified** (old and new text) or **Removed** (with reason), for example "**Modified** DES-0001 R-003".
- Never reuse a rule ID; new rules take the next unused ID in their design.
- On acceptance, the only edits to the original are its `Amended by` list and a note on each affected rule (for example, "Modified by DES-0007").

### Supersedes

A superseding design is complete on its own. `Supersedes` lists every design it replaces, including absorbed amendments; each of those gets `Superseded by` and Status `Superseded`, and stays in `accepted/` as a record.
