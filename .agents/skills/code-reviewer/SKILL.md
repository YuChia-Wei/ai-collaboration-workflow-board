---
name: code-reviewer
description: "Review selected code, a diff or concrete implementation guidance for actionable defects against intended behavior and target-owned rules. Use for artifact-based findings; causal investigation of an observed symptom belongs to diagnosis. Keep review read-only."
---

# code-reviewer

Codex entry for `code-reviewer@0.2.30`: read [the installed skill](../../../.ai/core/skills/code-reviewer/SKILL.md).
Resolve its [metadata](../../../.ai/core/skills/code-reviewer/skill-package.yaml) with the installed skill directory
as the explicit `package_root`.

This package declares `configuration: null`. It needs no framework configuration file or managed record store. Obtain only the target inputs required by the selected operation.

Selected installed resources:

- [references/knowledge.md](../../../.ai/core/skills/code-reviewer/references/knowledge.md)
- [references/review.md](../../../.ai/core/skills/code-reviewer/references/review.md)

For the selected operation, read its declared instructions when `execution: instruction`; use its declared tool when `execution: tool`.

Apply runtime requirements to their declared `for_operations`; an unavailable requirement leaves those operations unavailable.

Follow the installed skill's `knowledge_consumption` allowlist and selected binding for exact package versions, operations and resources. An optional missing package or resource makes its named coverage unavailable. Required dependencies must be present before use.
