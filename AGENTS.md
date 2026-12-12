# Workflow Board collaboration

This is the Workflow Board product repository. Keep all product code, standalone package manifests, lockfiles, build and test configuration,
and .NET solutions under `src/`. GitHub Actions workflows live in `.github/workflows/`.
Use the root README and the [.NET run guide](src/README.md)
for this branch. Product specifications and portable contracts may cover behavior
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

Follow [the Board Git policy](.dev/standards/git.md) for issue subjects, workflow evidence and actual contributor attribution.
Commit a behavior with its direct tests by default. Test-first commits should
record the observed failure and the follow-up result. Keep package versions in `src/Directory.Packages.props`. Run `npm run build` and `npm test` from `src` for integrated changes.

## Installed skills

Framework v0.24.2 is selected in `.ai/project/installation.json` and verified by
`.ai/framework.lock`. Codex entries are `.agents/skills/<id>/SKILL.md`; read the
selected entry and only its applicable references. Installed resources under
`.ai/core/` and runtime entries are managed; change selection and reinstall through
the pinned installer rather than editing those files.

| Need | Skill IDs |
| --- | --- |
| Establish or refresh the collaboration starting point | `ai-context-init` |
| Requirements and specifications | `requirement-author`, `spec-author`, `problem-frame-author` |
| Domain modeling and software architecture | `domain-model-designer`, `software-architect` |
| Test design and formal test specifications | `test-designer` |
| Diagnosis, implementation and review | `diagnostic-analyst`, `local-change-implementer`, `slice-implementer`, `code-reviewer` |
| Compliance and stage selection | `spec-compliance-validator`, `software-development-orchestrator` |
| Decisions, observations and PR content | `adr-author`, `lesson-author`, `pr-author` |

`engineering-common@0.4.4` and `dotnet@0.3.9` are installed as optional guidance
with an empty bindings list. Select relevant resources explicitly and preserve
Board's existing decisions. The ASP.NET Core and React application has its
own [run guide](src/README.md). `ai-context-auditor`,
`ai-context-governance`, local backlog, `user-story-author`, `workflow-records`,
Claude entries and sub-agent profiles are not selected.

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

See `FRAMEWORK-INSTALLATION.md` for exact selection, validation and maintenance.

## Repository-specific starting point

Open `src/Board.slnx` for the .NET projects. Gateway is the
YARP entry point. Board/Presentation hosts the API. ProductPlanning groups ProductRegistry and ProductBacklog. Sources groups SourceCatalog and SourceReplica. Delivery, WorkflowCollaboration and WorkRecords each own a domain and application pair. Preserve responsibility and independent revisions inside each pair.
Board/Infrastructure contains the SQLite adapters. See the [product specification index](.dev/specs/README.md). Frontend/Web builds and serves React independently. Follow the root README for dependency installation, build and
the browser smoke test. Use the actual results of local runs and hosted CI when
reporting validation. Keep deployment subject to the user's authorization.
