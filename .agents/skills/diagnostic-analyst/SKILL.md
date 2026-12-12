---
name: diagnostic-analyst
description: "Diagnose an observed failure or performance symptom using falsification, bounded reproduction and controlled causal isolation; report uncertainty and a repair proposal without granting repair authority."
---

# diagnostic-analyst

Codex entry for `diagnostic-analyst@0.1.0`: read [the installed skill](../../../.ai/core/skills/diagnostic-analyst/SKILL.md).
Resolve its [metadata](../../../.ai/core/skills/diagnostic-analyst/skill-package.yaml) with the installed skill directory
as the explicit `package_root`.

This package declares `configuration: null`. It needs no framework configuration file or managed record store. Obtain only the target inputs required by the selected operation.

Selected installed resources:

- [references/diagnose.md](../../../.ai/core/skills/diagnostic-analyst/references/diagnose.md)

For the selected operation, read its declared instructions when `execution: instruction`; use its declared tool when `execution: tool`.

Apply runtime requirements to their declared `for_operations`; an unavailable requirement leaves those operations unavailable.
