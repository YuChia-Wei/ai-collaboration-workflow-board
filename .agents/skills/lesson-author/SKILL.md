---
name: lesson-author
description: "Capture evidence-qualified observations, record mapped owner acceptance, and preserve lifecycle history."
---

# lesson-author

Codex entry for `lesson-author@0.2.0`: read [the installed skill](../../../.ai/core/skills/lesson-author/SKILL.md).
Resolve its [metadata](../../../.ai/core/skills/lesson-author/skill-package.yaml) with the installed skill directory
as the explicit `package_root`.

Obtain the caller's explicit `project_root`, configuration selection and operation. The project-owned `.ai/project/framework.json` is not supplied by this entry. Pass the chosen configuration path explicitly under the installed skill's contract; do not infer it from the current working directory.

Selected installed resources:

- [references/configuration.md](../../../.ai/core/skills/lesson-author/references/configuration.md)
- [references/example.md](../../../.ai/core/skills/lesson-author/references/example.md)
- [references/operations.md](../../../.ai/core/skills/lesson-author/references/operations.md)
- [schemas/lesson-record-v2.schema.json](../../../.ai/core/skills/lesson-author/schemas/lesson-record-v2.schema.json)
- [schemas/lesson-record.schema.json](../../../.ai/core/skills/lesson-author/schemas/lesson-record.schema.json)
- [scripts/lesson.py](../../../.ai/core/skills/lesson-author/scripts/lesson.py)
- [templates/lesson.md](../../../.ai/core/skills/lesson-author/templates/lesson.md)

Use the declared tool interface for the selected operation.

Apply runtime requirements to their declared `for_operations`; an unavailable requirement leaves those operations unavailable.
