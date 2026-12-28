---
name: spec-compliance-validator
description: "Plan complete criterion and evidence coverage, review specification semantics against selected criteria, or assess authentic target evidence against every required criterion in a fixed scope. Keep structural, semantic and runtime conclusions separate."
---

# spec-compliance-validator

Codex entry for `spec-compliance-validator@0.1.2`: read [the installed skill](../../../.ai/core/skills/spec-compliance-validator/SKILL.md).
Resolve its [metadata](../../../.ai/core/skills/spec-compliance-validator/skill-package.yaml) with the installed skill directory
as the explicit `package_root`.

This package declares `configuration: null`. It needs no framework configuration file or managed record store. Obtain only the target inputs required by the selected operation.

Selected installed resources:

- [profiles/dotnet.md](../../../.ai/core/skills/spec-compliance-validator/profiles/dotnet.md)
- [references/compliance.md](../../../.ai/core/skills/spec-compliance-validator/references/compliance.md)
- [references/legacy-intake.md](../../../.ai/core/skills/spec-compliance-validator/references/legacy-intake.md)
- [references/report-template.md](../../../.ai/core/skills/spec-compliance-validator/references/report-template.md)

For the selected operation, read its declared instructions when `execution: instruction`; use its declared tool when `execution: tool`.

Apply runtime requirements to their declared `for_operations`; an unavailable requirement leaves those operations unavailable.
