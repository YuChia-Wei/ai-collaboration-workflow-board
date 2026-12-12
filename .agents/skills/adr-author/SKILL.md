---
name: adr-author
description: "Record architectural alternatives, capture a mapped owner decision, and preserve decision history without claiming implementation."
---

# adr-author

Codex entry for `adr-author@0.1.0`: read [the installed skill](../../../.ai/core/skills/adr-author/SKILL.md).
Resolve its [metadata](../../../.ai/core/skills/adr-author/skill-package.yaml) with the installed skill directory
as the explicit `package_root`.

Obtain the caller's explicit `project_root`, configuration selection and operation. The project-owned `.ai/project/framework.json` is not supplied by this entry. Pass the chosen configuration path explicitly under the installed skill's contract; do not infer it from the current working directory.

Selected installed resources:

- [references/WHEN-TO-CREATE-ADR.MD](../../../.ai/core/skills/adr-author/references/WHEN-TO-CREATE-ADR.MD)
- [references/configuration.md](../../../.ai/core/skills/adr-author/references/configuration.md)
- [references/example.md](../../../.ai/core/skills/adr-author/references/example.md)
- [references/operations.md](../../../.ai/core/skills/adr-author/references/operations.md)
- [schemas/adr-record.schema.json](../../../.ai/core/skills/adr-author/schemas/adr-record.schema.json)
- [scripts/adr.py](../../../.ai/core/skills/adr-author/scripts/adr.py)
- [templates/adr.md](../../../.ai/core/skills/adr-author/templates/adr.md)

Use the declared tool interface for the selected operation.

Apply runtime requirements to their declared `for_operations`; an unavailable requirement leaves those operations unavailable.
