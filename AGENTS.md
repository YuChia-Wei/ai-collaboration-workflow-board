# Workflow Board collaboration

This is the Workflow Board product repository. Keep all product code, standalone package manifests, lockfiles, build and test configuration,
and .NET solutions under `src/`. GitHub Actions workflows live in `.github/workflows/`.
Use the [root README](README.md) for dependency installation and startup.
Product specifications and portable contracts may cover behavior
beyond the current .NET implementation.
GitHub Issues and Projects remain the work authority. Preserve unrelated changes;
installation, implementation, push, PR, merge, closure and deployment retain the
user's actual authorization.

Keep development design, specifications and accumulated development resources
under `.dev/`; use [the development index](.dev/README.md) and
[product evolution design](.dev/design/product-evolution/README.md) as navigation.
`Docs/` and `Notes/`, when used, are for formal project documentation or notes,
not the default location for development accumulation. Dated design snapshots
do not replace live Issues/Projects or authorize implementation.

## Code discovery

Prefer codebase-memory-mcp `search_graph`, `trace_path`, `get_code_snippet`, and
`query_graph`; index missing/stale projects first. Use tracked-file fallback when
the graph is insufficient, and text search for literals, configuration and prose.
For cross-project .NET refactoring, prefer Rider MCP for semantic references
and diagnostics after checking the loaded solution and checkout. See the
[Board development rules](.dev/standards/development.md) for fallbacks, shared
file ownership and keeping decisions and both diagram formats current.

## Git and validation

Follow [the Board Git policy](.dev/standards/git.md) for commit scope, subjects
with or without an Issue, workflow and test-first evidence, and contributor attribution.
Keep package versions in `src/Directory.Packages.props`. Run `npm run build`
and `npm test` from `src` for integrated changes. See the
[run guide](src/README.md#驗證) for browser settings and test coverage.
Report local runs and hosted CI results separately.

## Installed skills

The [project selection](.ai/project/installation.json) and [installer lock](.ai/framework.lock)
record the installed Framework release and packages. Codex entries are
`.agents/skills/<id>/SKILL.md`. Read the selected entry and only its
applicable references. Installed resources under
`.ai/core/` and runtime entries are managed; change selection and reinstall through
the pinned installer rather than editing those files.

| Need | Skill IDs |
| --- | --- |
| Establish or refresh the collaboration starting point | `ai-context-init` |
| Audit or compare context read-only, including simplification proposals | [`ai-context-auditor`](.agents/skills/ai-context-auditor/SKILL.md) |
| Design a Web interaction or review an existing journey | [`ui-ux-designer`](.agents/skills/ui-ux-designer/SKILL.md) · [Board Web guidance](.dev/standards/development.md#web-介面設計與審查) |
| Requirements and specifications | `requirement-author`, `spec-author`, `problem-frame-author` |
| Domain modeling and software architecture | `domain-model-designer`, `software-architect` |
| Test design and formal test specifications | `test-designer` |
| Diagnosis, implementation and review | `diagnostic-analyst`, `local-change-implementer`, `slice-implementer`, `code-reviewer` |
| Compliance and stage selection | `spec-compliance-validator`, `software-development-orchestrator` |
| Decisions, observations and PR content | `adr-author`, `lesson-author`, `pr-author` |

Keep audit findings separate from authorized edits to project-owned guidance.
`engineering-common` and `dotnet` are installed as optional guidance
with an empty bindings list. For .NET changes and reviews, follow
[Board's .NET decisions and checks](.dev/standards/development.md#net-開發與審查).
Select relevant resources explicitly within the skill operation's scope.
Links alone do not establish rule adoption or review coverage.
`ai-context-governance`, local backlog, `user-story-author`, `workflow-records`,
Claude entries and sub-agent profiles are not selected.

For an operation that requires Python, use `uv python find --no-python-downloads`
first. If it needs PyYAML, check `uv pip show --python <path> PyYAML` and
verify the import with that same interpreter. A missing `python3` alias or a
package missing from one environment is inconclusive. See the
[Framework guide](FRAMEWORK-INSTALLATION.md#python-與-pyyaml) for environment
selection, validation and maintenance.

## Portable specifications

Use product vocabulary, observable behavior, invariants, failures and acceptance
criteria when authoring specs. Keep implementation language, persistence adapters
and test bindings explicit and separate from the behavior contract. A future
language change still requires implementing and validating those contracts.
Use `spec-author` for production, entity and adapter specifications; use
`test-designer` for formal test specifications. Installing either does not
establish complete product specifications or executed test evidence.
Choose the requested artifact and destination before writing; no spec, ADR,
Lesson, PR store or framework configuration is implicitly initialized.

## Repository-specific starting point

Open `src/Board.slnx` for the .NET projects. Gateway is the
YARP entry point. Board/Presentation hosts the API. ProductPlanning groups ProductRegistry and ProductBacklog.
ExternalSources is a supporting subdomain with two bounded contexts. SourceObservation owns replaceable product observations. SourceArchive owns fixed catalog reads and immutable work replicas. Keep their revisions, receipts and write authority independent. See [the decision](.dev/design/decisions/external-sources.md).
Delivery, WorkflowCollaboration and WorkRecords each own a domain and application pair. Preserve responsibility and independent revisions inside each pair.
Each group owns its SQLite project under `<group>/Infrastructure/<group>.Sqlite`.
Board/Composition connects these adapters within the calling operation's transaction.
BuildingBlocks/SqliteSupport holds connection helpers. See the [product specification index](.dev/specs/README.md).
Tests are grouped under `src/Tests/<group>`. Use the [Given–When–Then conventions](.dev/standards/development.md#用方法描述測試情境).
Frontend/Web builds and serves React independently.

## Rust comparison work

Start with the [Rust development handoff](.dev/guides/rust-development.md) and
[shared ProductRegistry cases](.dev/specs/tests/product-registry-conformance.test-spec.md).
Keep Rust modules beside the corresponding domain or entry point under `src/`
in Rust-suffixed directories. The two comparison targets are a Rust Web API
and a native desktop application with both core and UI in Rust. Keep .NET
independent as the reference. Use the same fixtures and separate data spaces.
Report direct HTTP, Gateway/browser, desktop core and platform UI evidence separately.
