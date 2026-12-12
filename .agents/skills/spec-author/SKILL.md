---
name: spec-author
description: "Draft or normalize System Specifications and Behavior Scenarios from sourced requirements, accepted design and concrete examples. Preserve general contracts, representative histories, identities and unresolved decisions without inventing authority."
---

# spec-author

Codex entry for `spec-author@0.3.11`: read [the installed skill](../../../.ai/core/skills/spec-author/SKILL.md).
Resolve its [metadata](../../../.ai/core/skills/spec-author/skill-package.yaml) with the installed skill directory
as the explicit `package_root`.

This package declares `configuration: null`. It needs no framework configuration file or managed record store. Obtain only the target inputs required by the selected operation.

Selected installed resources:

- [references/adapter-template.md](../../../.ai/core/skills/spec-author/references/adapter-template.md)
- [references/authoring.md](../../../.ai/core/skills/spec-author/references/authoring.md)
- [references/behavior-scenarios-template.md](../../../.ai/core/skills/spec-author/references/behavior-scenarios-template.md)
- [references/entity-template.md](../../../.ai/core/skills/spec-author/references/entity-template.md)
- [references/knowledge.md](../../../.ai/core/skills/spec-author/references/knowledge.md)
- [references/production-template.md](../../../.ai/core/skills/spec-author/references/production-template.md)
- [references/spec-guide.md](../../../.ai/core/skills/spec-author/references/spec-guide.md)
- [references/spec-organization-guide.md](../../../.ai/core/skills/spec-author/references/spec-organization-guide.md)

For the selected operation, read its declared instructions when `execution: instruction`; use its declared tool when `execution: tool`.

Apply runtime requirements to their declared `for_operations`; an unavailable requirement leaves those operations unavailable.

Follow the installed skill's `knowledge_consumption` allowlist and selected binding for exact package versions, operations and resources. An optional missing package or resource makes its named coverage unavailable. Required dependencies must be present before use.
