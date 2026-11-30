# DES-NNNN: [Title]

| Field | Value |
|---|---|
| Status | Proposed |
| Author(s) | [name] |
| Created | YYYY-MM-DD |
| Supersedes | — |
| Superseded by | — |
| Amends | — |
| Amended by | — |

---

**▶ START OF INSTRUCTIONS — delete everything from here to END OF INSTRUCTIONS before submitting.**

## Instructions

- Copy this file to `docs/design/proposed/DES-NNNN-short-title.md`.
- Fill in every **(Required)** section and keep its marker. Other sections are
  optional; delete them if unused.
- Replace `[placeholders]` and remove the guidance blockquotes.
- Follow [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119) /
  [RFC 8174](https://www.rfc-editor.org/rfc/rfc8174): use MUST, MUST NOT, SHOULD,
  SHOULD NOT and MAY in capitals for requirements, and only for requirements.
- `Amended by` and `Supersedes` are comma-separated lists of design IDs, newest first
  (prepend new IDs); `Amends` and
  `Superseded by` hold exactly one ID. For amending or superseding a design, see
  [`docs/design/README.md`](../design/README.md#changing-an-accepted-design).

**◀ END OF INSTRUCTIONS**

---

## 1. Background / Context (Required)

> What does a reader need to know to understand this design? Describe the current state
> of the system, relevant prior designs (link them), constraints, and any research or
> evidence. State facts, and link to sources.

## 2. Problem Definition (Required)

> What is wrong or missing, who is affected, and why it matters now. Specific,
> observable, and independent of any solution.

### 2.1 Goals (Required)

- [Goal 1]

### 2.2 Non-goals

- [Explicitly out of scope]

## 3. Solution (Required)

> Components, data flow, interfaces, configuration, and user-visible behavior.
> Use diagrams or examples where useful.

### 3.1 Overview

### 3.2 Detailed design (Required)

### 3.3 Rules (Required)

> One normative statement per rule, with a rationale and the test(s) in Section 5 that
> verify it. Prefer mechanically enforceable rules. For SHOULD rules, state when
> deviation is acceptable. In an amendment, list only changed rules, for example
> "**Modified** DES-0001 R-003".

| ID | Rule | Rationale | Verified by |
|---|---|---|---|
| R-001 | The system MUST … | [why] | T-001 |
| R-002 | The system SHOULD … | [why; when deviation is acceptable] | T-002 |
| R-003 | The system MAY … | [why] | T-003 |

### 3.4 Compatibility and migration

> Effects on users, public APIs, configuration, and data; migration path for breaking changes.

### 3.5 Security and risk

> Threats, failure modes, and mitigations.

## 4. Alternatives Considered (Required)

> Each realistic alternative, including "do nothing" and "use an existing tool",
> and why it was rejected.

### 4.1 [Alternative A]

- **Description:**
- **Pros:**
- **Cons:**
- **Why rejected:**

### 4.2 Do nothing

- **Description:**
- **Why rejected:**

## 5. Testing (Required)

> End-to-end verification. Cover every MUST / MUST NOT rule with at least one test,
> including cases that should be rejected or fail safely.

| ID | Scenario | Steps | Expected result | Rules covered |
|---|---|---|---|---|
| T-001 | [scenario] | [given / when] | [then] | R-001 |

## 6. FAQ

> Questions reviewers and implementers are likely to ask, with answers.

**Q: [Question]**

A: [Answer]

## 7. Open Questions

- [Question] — [owner]

## 8. Decision (Required)

> Completed by the decision maker.

- **Outcome:** Accepted | Denied
- **Date:**
- **Decided by:**
- **Rationale:**
- **Conditions / follow-ups:**
