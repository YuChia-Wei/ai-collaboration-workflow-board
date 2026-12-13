---
name: software-development-orchestrator
description: Coordinate software development from high-level intent or an existing checkpoint through the needed specialist stages, authorization, validation, handoffs and closeout. Use for connected work that needs stage sequencing; keep bounded single-stage requests with their selected specialist.
---

# Software development orchestrator

Use `orchestrate` to turn an authorized development outcome into the needed
stages and carry them through their actual results. Use `resume` to reconcile an
existing checkpoint with current project truth before continuing. Read the
[orchestration method](references/orchestrate.md) for both instruction operations
declared in [package metadata](skill-package.yaml).

Select stages from the user's outcome, accepted artifacts and unresolved
decisions. Preserve explicitly selected skills and existing authorization. A
small local change does not need a requirements-to-release pipeline.

The project owns engineering rules, workflow policy, records, commands and
external actions. The skill works without a configuration, script or store.
At each operation
[check the current settings](references/orchestrate.md#resolve-issue-operations).
A handoff can continue without issue routing when no issue read or write is
needed. Keep unavailable specialist support explicit.

This instruction package coordinates stages. It neither implements the
retired `0.1.0` record tools nor migrates their data. Package status alone
cannot prove execution, review or acceptance.

Distinguish the unresolved question before selecting work: stakeholder behavior,
domain language/invariant ownership, software mechanisms, precise contracts or
verification design. Use feedback to return to that owner, keeping shared sources
and accepted status. GWT examples and new classes alone do not create stages.
A bounded technical experiment needs explicit scope, evidence signals and a stop;
its observations do not establish production acceptance.
