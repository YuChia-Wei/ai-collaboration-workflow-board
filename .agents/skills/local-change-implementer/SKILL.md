---
name: local-change-implementer
description: "Implement one authorized operation on one technical target and its direct call sites or immediate tests while preserving accepted public contracts and architecture. Use a slice when the goal requires coordinated behavior or contract changes."
---

# local-change-implementer

Codex entry for `local-change-implementer@0.2.29`: read [the installed skill](../../../.ai/core/skills/local-change-implementer/SKILL.md).
Resolve its [metadata](../../../.ai/core/skills/local-change-implementer/skill-package.yaml) with the installed skill directory
as the explicit `package_root`.

This package declares `configuration: null`. It needs no framework configuration file or managed record store. Obtain only the target inputs required by the selected operation.

Selected installed resources:

- [references/implement.md](../../../.ai/core/skills/local-change-implementer/references/implement.md)
- [references/knowledge.md](../../../.ai/core/skills/local-change-implementer/references/knowledge.md)
- [references/testing.md](../../../.ai/core/skills/local-change-implementer/references/testing.md)

For the selected operation, read its declared instructions when `execution: instruction`; use its declared tool when `execution: tool`.

Apply runtime requirements to their declared `for_operations`; an unavailable requirement leaves those operations unavailable.

Follow the installed skill's `knowledge_consumption` allowlist and selected binding for exact package versions, operations and resources. An optional missing package or resource makes its named coverage unavailable. Required dependencies must be present before use.
