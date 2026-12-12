---
name: pr-author
description: "Prepare pull request content and records bound to an actual Git comparison, or perform explicitly authorized GitHub PR read/create/update operations. Defect review and merge administration retain their own routes."
---

# pr-author

Codex entry for `pr-author@0.1.2`: read [the installed skill](../../../.ai/core/skills/pr-author/SKILL.md).
Resolve its [metadata](../../../.ai/core/skills/pr-author/skill-package.yaml) with the installed skill directory
as the explicit `package_root`.

Obtain the caller's explicit `project_root`, configuration selection and operation. The project-owned `.ai/project/framework.json` is not supplied by this entry. Pass the chosen configuration path explicitly under the installed skill's contract; do not infer it from the current working directory.

Selected installed resources:

- [references/configuration.md](../../../.ai/core/skills/pr-author/references/configuration.md)
- [references/example.md](../../../.ai/core/skills/pr-author/references/example.md)
- [references/github.md](../../../.ai/core/skills/pr-author/references/github.md)
- [references/operations.md](../../../.ai/core/skills/pr-author/references/operations.md)
- [schemas/pr-record.schema.json](../../../.ai/core/skills/pr-author/schemas/pr-record.schema.json)
- [scripts/github.py](../../../.ai/core/skills/pr-author/scripts/github.py)
- [scripts/pr.py](../../../.ai/core/skills/pr-author/scripts/pr.py)
- [templates/pr.md](../../../.ai/core/skills/pr-author/templates/pr.md)

Use the declared tool interface for the selected operation.

Apply runtime requirements to their declared `for_operations`; an unavailable requirement leaves those operations unavailable.
