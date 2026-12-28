# Development orchestration method

## Select the work

Start from the requested outcome, observable acceptance, current artifacts and
existing authorization. A high-level feature or connected change can activate
orchestration without the user naming this skill. Keep an explicit specialist
selection and bounded single-stage request with its owner. AI-context audits,
context maintenance, installation and release administration retain their own
owners; their presence does not turn them into product development stages.

Use the project's workflow policy and handoff needs. Do not impose a workflow,
branch, Issue or approval per skill. Preserve existing formats, templates,
locations and writers. Never create a second store. Without a selected format,
keep the plan and progress in conversation unless durable handoff is needed.
Resolve that format first. Never invent a schema, convert old records or treat
chat as durable storage.

Only when the project selects a workflow-record entry, use it for bounded
context. Keep the full provider/store/workflow reference. Read required
documents at the returned revisions and disclose missing or truncated content.
Checkpoint with the expected revision, source identity and stable operation ID.
Resolve uncertain writes through the same provider's operation result before
retrying. An unavailable provider cannot authorize a fallback write or a
second writable copy.

Group work that shares one outcome, authorization, review and integration
boundary. Sequence dependencies; parallelize only independent work with suitable
isolation and available delegation. Keep one integration owner and comply with
the project's writer and review isolation rules.

## Resolve issue operations

For each `orchestrate` or `resume`, use only the configuration explicitly
selected by the caller or target. No selection means package defaults.
Never search for or create a file. Reread any selected file each time.

- For a selected file, require a JSON object with integer `config_version: 2`
  and only optional `skills` and `constraints` objects. Reject duplicate keys,
  nonfinite values, invalid Unicode and non-object namespaces. Validate only
  `skills.software-development-orchestrator` (absent means `{}`) against its
  [schema](../schemas/issue-control-settings.schema.json). Ignore other
  namespaces and local or invocation overrides. Block issue work if the
  selected file is missing, unreadable or invalid. Never default on error.
- **No issue read or write needed** — Keep any item references. Skip the
  routing guide and provider calls. A reference alone requires neither.
- **Issue work needed**, including a lookup required by project policy —
  Apply [issue routing](issue-control.md) before selecting tools, even with
  default settings. Settings select a route and grant no permissions.
  Verify authority and availability separately. Never substitute an
  unavailable explicit route. Continue independent authorized work.

## Resolve capabilities and sequence stages

For affected operations resolve team requirements first. If adopted, use
engineering-policy with the team's explicit decision. Required means stop
dependent work without an eligible match. Prefer a verified preferred route,
use optional ones only for a concrete need and never run disabled routes.
Local preferences can order approved alternatives only. Ignore them in CI.
Probe the current worktree, revision, solution, operation and permissions anew
after edits, upgrades or host changes. Stale or empty indexes prove no absence.
For docs alone, avoid IDE setup. Keep required build and test gates independent.

Start with one capable everyday model and bounded context. Reuse verified
facts until affected. On quota exhaustion, missing models or restricted
services, continue deterministic work and explicitly allowed alternatives.
Retain required independent checks. Escalate only for a named unresolved risk
within approved cost and data boundaries. Retry after a relevant change only.

Choose stages for the remaining decisions. Use accepted requirements, designs
and specs directly, retaining their source, scope and status. Reopen only a
gap or conflict that affects the outcome. Diagnose an unexplained failure
before choosing a repair.

In the existing plan, identify the owner, inputs, output and dependencies of
each needed stage. For each check, state the claim, expected evidence, owner
and trigger. Preserve required gates and accepted cases. Plan shared checks
once where their inputs come together. Implementers refine conditional checks
as the actual impact becomes clear.

## Choose the next work from the unresolved question

Keep the user's selection first, then the project's route. Skip the table for
a settled handoff. For an unresolved owner, match the output to the available
skill's description and operation. These defaults apply only when installed.

| Unresolved question | Needed output | Default candidate skill |
| --- | --- | --- |
| What value, behavior or business policy should the product deliver? | A clarified requirement, PRD or Feature with observable acceptance and any decision still owed by the stakeholder. | `requirement-author` |
| How should this user outcome be split, expressed or reviewed as a Story? | A Story plan, draft, normalized Story or review of the whole Story or selected acceptance criteria. | `user-story-author` |
| Who owns a business rule, state change or consistency requirement? | Clarified domain language, a model or a review of its responsibilities and invariants. | `domain-model-designer` |
| How can someone find an action on a website, understand its result and recover from a mistake? | A proposed journey, responsive layout and observable states, or a critique of the supplied interface. Leave implementation and test design with their owners. | `ui-ux-designer` |
| Which structure or mechanism can meet the accepted behavior and quality constraints? | A design or review of dependencies, ports and integration mechanisms. Refer any required business-rule change to its owner. | `software-architect` |
| How should general contracts or representative product histories be expressed? | A scoped System Specification or directly authored Behavior Scenarios, embedded or standalone, using existing sources, IDs and confirmation states. The product behavior manual links both for human reading. | `spec-author` |
| Is a proposed mechanism feasible? | Evidence from an authorized lookup or bounded experiment with success and refutation signals and a stopping condition. | Direct investigation under project policy |
| Where and how can the behavior be verified? | A test design, formal test specification or design review identifying the boundary, data and independent source of expected results. | `test-designer` |
| Why does observed behavior differ from the expected result? | Causal evidence, remaining uncertainty and a repair proposal. | `diagnostic-analyst` |
| Can one technical operation and its direct callers preserve the accepted contracts and responsibility boundaries? | A bounded implementation and immediate checks, including any necessary direct call-site edits. | `local-change-implementer` |
| Must implementation coordinate responsibilities for one behavior or refactor, change a public contract, or deliver a concrete test slice? | One coherent increment with its internal edits and verification across the affected boundaries. | `slice-implementer` |
| What defects are present in this code, diff or concrete implementation guidance? | Review findings against intended behavior and target rules. | `code-reviewer` |
| How will every selected criterion be checked, or does a fixed subject satisfy it? | A coverage plan, specification review or evidence-based assessment when requested or required. | `spec-compliance-validator` |
| What happened when a selected check ran? | Actual results from the target's commands and prerequisites. | Direct test execution under target policy |

The experimental `problem-frame-author` requires explicit installation selection.
When it is installed and an existing project decision or current task selects a
problem frame/CBF purpose, use it directly without requiring the caller to name
the skill or repeat approval. Preserve existing snapshot write authority.
Do not install it as an ordinary default stage. Ordinary
requirements, specifications and compliance work remain independently usable.
If selected CBF structural evidence is required, use a genuine supplied owner
result or the explicitly selected author; without either, report that structural
coverage unavailable and continue only unaffected work.

Reassess scope before the first edit that would exceed a local operation.
Several direct callers can stay local. A single file can require a slice if it
changes a public contract or coordinates responsibilities. Identify the behavior,
affected boundaries and checks that must move together. When the wider slice
fits accepted decisions and existing authorization, select it and carry the
local findings forward. If a compatibility, business or scope decision is open,
return that decision to its owner before dependent edits. The slice owns its
internal local operations without a handoff per method.

Read the selected owner's entry and applicable operation before applying it.
If no matching skill exists, direct execution of a bounded capability may remain
possible under project policy. Label that fallback, its method and limits. If a
required capability, permission or evidence is unavailable, mark that stage
blocked and continue independent authorized work. A similarly named skill is not
proof of equivalent scope, availability or output.

Resolve the blocking unknowns of one increment at a time. Keep experimental
observations and limitations separate from production acceptance and
stakeholder decisions.

Use feedback to select the next work: an example contradicting a rule returns
to requirements; unclear invariant ownership to domain modeling; an infeasible
mechanism to architecture; a test environment/control issue to the test/execution
owner. Do not change an assertion or implementation simply to hide a semantic
conflict. Keep the affected decision open and continue independent authorized work.

Behavioral examples can remain in requirements, Stories, models and specs. GWT
alone does not route to test design; requested levels, data, isolation, oracle
machinery or coverage do. Preserve the same source/example IDs and accepted,
proposed, observed and unknown status across these handoffs. Complete one coherent
increment, obtain its necessary verification, then use actual feedback for the
next increment. No fixed domain-to-architecture-to-spec-to-test chain, extra
record family or per-skill task/agent is required.

## Public requirements and workflow records

Public Issues, Epics, Features and Stories must explain requirements,
functional decisions, revisions, status, dependencies and completion.
Product permissions belong there too. Before each public update, exclude
execution approval and its history, agent handoffs and resume checkpoints.
Those must use the selected workflow. If unavailable, report the gap.
Never use an Issue body or comment as a fallback, impose a provider or
treat a requirement link as authorization.

## Execute and hand off

Carry forward the accepted sources, resolved decisions, constraints,
authorization and relevant results. Give the next owner the remaining
question and affected scope. A stage change alone needs no fresh approval,
specification or test run. Analysis and review grant no new authority.
Resolve a new conflict before dependent work.
Push, PR, merge, release, provider writes, credentials and adoption each
require applicable authority.

Apply the selected specialist skill in the current session when it can complete
the stage with the context and authority already available. Prefer deterministic
tools for mechanical work. Honor explicit executor choices and the target's
writer and independent-review rules.

For example, one executor can change a behavior, its callers and its tests as
one slice. If the user assigns that slice to a worker, keep it together there.
When the target requires independent review, give the reviewer the fixed change
and acceptance criteria separately from the author's work.

Delegate when required or when an isolated assignment offers a concrete benefit,
such as investigating two independent upgrade paths in parallel. For a delegated
assignment, follow the [worker selection and handoff instructions](delegation.md).

Before splitting, assign one integrator and owners for shared solutions,
packages, assembly wiring, contracts, acceptance scripts, CI and Git. Isolate
writers. Agree on handoff checks and integration order. Check each proposed
commit against its own tree for references, projects and runnable test entries.
Review each stage against its criteria before dependent work. Resolve
conflicting results with their owners and retain their original evidence.
At milestones, perform required clean restores, builds and affected tests.
Verify the integrated tip against its own gates. A worker's result alone
cannot establish a commit, integrated build or hosted check.

## Reuse evidence by claim

Compare each conclusion with the original subject, check, inputs and
dependencies. Use the actual diff and relevant environment. Retain failures
and observe any mandatory freshness rule before accepting earlier results.

| What changed? | Action |
| --- | --- |
| Only the stage, executor or commit identity | Verify relevant content and rules are equivalent. Cite the original result and why it applies. Never relabel it as a new run. |
| Behavior, data, fixtures, assertions, dependency or relevant environment | Identify which claim lost support and why. Recheck that part and keep independent results. |
| Impact or original evidence is unclear | Inspect the specific gap. Leave the claim unverified until supported. |
| The user or target requires a fresh check or independent review | Obtain it on the required subject, even if local results still apply. Read live provider state when the decision depends on it. |

Confirm necessity before execution and coverage afterward. Preserve security,
release and acceptance obligations. Only their owner may change requirements.
Use the target's supported checks, including reproduction, TDD or incremental
runs when useful. Prose or whitespace needs testing when it affects parsing,
schema, output or behavior. Large integrations, end-to-end, usability,
installation, upgrade or costly AI checks need an affected boundary or an
explicit request or accepted criterion. Explain reuse and omissions briefly
in the existing result. No separate receipt or exhaustive inventory is needed.

Record prerequisites, environment and actual outcomes. Unit,
fixture or static evidence cannot satisfy a criterion requiring integration,
native, hosted or product execution. Keep failed attempts and distinguish
`passed`, `failed`, `blocked-by-environment`, `not-run`, `not-applicable` and
owner-authorized deferrals. Never turn an environment blocker or deferral into a
pass. Follow the target's long-running validation and retry contract when applicable.
Do not manufacture an unavailable external execution route.

## Resume and close out

For `resume`, read the checkpoint and current artifacts, repository identity,
uncommitted changes, permissions and selected capabilities. Reconcile completed
work, dependencies, evidence freshness, outstanding approvals and next actions.
Keep IDs and history with the selected record owner. Check
[issue needs](#resolve-issue-operations) and [reuse by claim](#reuse-evidence-by-claim).
For example, a verified parser fixture can still cover unchanged parsing
after an export change. Check the new output separately. Revisit parsing
if its inputs change.
Unknown authority or conflicting state blocks only the affected continuation.

Before closeout, compare the actual results with acceptance and retain every
unresolved or deferred item. Report implementation, required tests, selected
compliance, review, commit, integration, release and adoption separately. A commit
or merge does not complete unfinished work; a local source fix does not establish
runtime acceptance. Complete only the outcome that the evidence supports.

When work remains, leave a usable checkpoint with source identities, accepted
decisions, actual results, remaining tasks/dependencies, approval boundaries,
blockers and a concrete next action. Use the project's supported record writer
and retention policy; do not delete or compact history as a closeout side effect.
Useful lessons, decisions, backlog items or promotion candidates may be handed
to their selected owners. A retrospective candidate is not an adopted rule.

Select knowledge by the needed output and unresolved question. BDD/DDD topic
availability does not require reading all topics or executing every authoring
stage. Reuse existing accepted designs, requirements and evidence.
