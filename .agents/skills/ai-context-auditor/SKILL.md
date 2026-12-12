---
name: ai-context-auditor
description: "Assess selected AI collaboration context, including whether project instructions can be simplified after a model change. Compare identified before/after subjects or return read-only findings. Export a report only when requested."
---

# ai-context-auditor

Codex entry for `ai-context-auditor@0.1.1`: read [the installed skill](../../../.ai/core/skills/ai-context-auditor/SKILL.md).
Resolve its [metadata](../../../.ai/core/skills/ai-context-auditor/skill-package.yaml) with the installed skill directory
as the explicit `package_root`.

This package declares `configuration: null`. It needs no framework configuration file or managed record store. Obtain only the target inputs required by the selected operation.

Selected installed resources:

- [references/audit.md](../../../.ai/core/skills/ai-context-auditor/references/audit.md)
- [references/simplification.md](../../../.ai/core/skills/ai-context-auditor/references/simplification.md)

For the selected operation, read its declared instructions when `execution: instruction`; use its declared tool when `execution: tool`.

Apply runtime requirements to their declared `for_operations`; an unavailable requirement leaves those operations unavailable.
