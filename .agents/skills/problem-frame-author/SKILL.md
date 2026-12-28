---
name: problem-frame-author
description: "Experimental, explicitly selected at installation. Draft or review one bounded commanded-behavior problem frame from selected intent and observations, preserve uncertainty, and create or read exact versioned CBF snapshots for a selected CBF purpose."
---

# problem-frame-author

Codex entry for `problem-frame-author@0.1.1`: read [the installed skill](../../../.ai/core/skills/problem-frame-author/SKILL.md).
Resolve its [metadata](../../../.ai/core/skills/problem-frame-author/skill-package.yaml) with the installed skill directory
as the explicit `package_root`.

Obtain the caller's explicit `project_root`, configuration selection and operation. The project-owned `.ai/project/framework.json` is not supplied by this entry. Pass the chosen configuration path explicitly under the installed skill's contract; do not infer it from the current working directory.

Selected installed resources:

- [references/authoring.md](../../../.ai/core/skills/problem-frame-author/references/authoring.md)
- [references/configuration.md](../../../.ai/core/skills/problem-frame-author/references/configuration.md)
- [references/example.md](../../../.ai/core/skills/problem-frame-author/references/example.md)
- [references/format.md](../../../.ai/core/skills/problem-frame-author/references/format.md)
- [references/operations.md](../../../.ai/core/skills/problem-frame-author/references/operations.md)
- [schemas/cbf-record-v1.schema.json](../../../.ai/core/skills/problem-frame-author/schemas/cbf-record-v1.schema.json)
- [scripts/problem_frame.py](../../../.ai/core/skills/problem-frame-author/scripts/problem_frame.py)
- [templates/cbf.md](../../../.ai/core/skills/problem-frame-author/templates/cbf.md)

For the selected operation, read its declared instructions when `execution: instruction`; use its declared tool when `execution: tool`.

Apply runtime requirements to their declared `for_operations`; an unavailable requirement leaves those operations unavailable.
