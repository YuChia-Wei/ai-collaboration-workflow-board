---
name: spec-author
description: Draft or normalize System Specifications and Behavior Scenarios from sourced requirements, accepted design and concrete examples. Preserve general contracts, representative histories, identities and unresolved decisions without inventing authority.
---

# Spec Author

Use `draft` or `normalize` to deliver either a **System Specification** (scoped
general contracts, data semantics, invariants and rejection effects) or **Behavior
Scenarios** (sourced normal/rejection histories across commands or events).
Follow [the authoring method](references/authoring.md). A scenario may be the
complete requested output.

Honor the target's template/schema and destination. Otherwise select the useful
prose outline:

- [Behavior Scenarios](references/behavior-scenarios-template.md), standalone or embedded
- System Specification: compose the needed [production/use-case](references/production-template.md),
  [entity/value-object](references/entity-template.md) or [adapter/interface](references/adapter-template.md) sections

The product behavior manual is the default human reading view, following business
flows and linking contracts and scenarios in one document or existing files.
[Presentation](references/spec-guide.md) and [organization](references/spec-organization-guide.md)
guidance adapt to the target's format and owners.

Reuse accepted designs and their source IDs. Keep proposals, unresolved decisions,
owner acceptance and observed/inferred evidence explicit. Resolve a conflict
between explicit skill selection and requested output with the caller. Formal
test-design artifacts belong to `test-designer`; system contracts retain their
observable acceptance and existing verification references.

Deliver the requested artifact within the user's existing scope and write
permission, preserving unrelated content. With no destination return it in the
conversation. Report authoring as authoring; business approval, implementation,
execution and compliance conclusions require their respective authority/evidence.

This instruction package works independently with no configuration, store or
programming runtime. Requested optional knowledge follows the [verified resource
protocol](references/knowledge.md) and metadata allowlist; report missing coverage
as unavailable and retain target-owned rule adoption.
