# Development orchestration method

## Select the work

Start from the requested outcome, observable acceptance, current artifacts and
existing authorization. A high-level feature or connected change can activate
orchestration without the user naming this skill. Keep an explicit specialist
selection and bounded single-stage request with its owner. AI-context audits,
context maintenance, installation and release administration retain their own
owners; their presence does not turn them into product development stages.

Choose direct work or a durable workflow from the project's actual policy and
handoff needs. Use its existing record format, templates, location and supported
writer when selected. Do not create a second store, convert old records or impose
one workflow, branch, Issue or approval per skill invocation. If no project record
format is selected, a concise plan and progress in the conversation suffice
unless durable handoff is required. Resolve that handoff format before depending
on persistence; do not invent a schema or claim a conversation is durable state.

When the project explicitly selects a workflow-record entry, obtain bounded
context through that entry and retain its complete provider/store/workflow
reference. Read required documents at their returned revisions; keep missing or
truncated context visible. Submit a checkpoint only with the expected input
revision, source identity and a stable operation ID. Reconcile an uncertain
write through the same provider's operation result before retrying. An unavailable
provider never authorizes a fallback write or a new writable copy. These are
conditional consumer instructions, not a requirement to install a store or a
claim that this instruction package supplies one. Existing project writers and
formats remain valid when no common entry is selected.

Group work that shares one outcome, authorization, review and integration
boundary. Sequence dependencies; parallelize only independent work with suitable
isolation and available delegation. Keep one integration owner and comply with
the project's writer and review isolation rules.

## Resolve issue operations

For both `orchestrate` and `resume`, read and validate the current optional
[issue-operation settings](issue-control.md) before selecting issue tools. Missing
or empty settings choose no framework route. An explicit experimental or project
route must be available; never silently fall back. Configuration changes do not
migrate items, change their provider references or grant permission.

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

Plan only the stages needed to reach the accepted outcome. For each, identify
its goal, inputs, output, owner, dependencies, check and pending decision. Already
accepted requirements, designs and specs are inputs; do not repeat their authoring
merely to fill a pipeline. Route an unexplained failure to diagnosis before
assuming a repair. Implementation may follow an already settled technical design
without another architecture pass.

During task planning, identify each validation's purpose, expected evidence,
owner, trigger and execution point. Distinguish mandatory target gates and
accepted acceptance requirements from checks conditional on an anticipated
impact. Schedule shared cross-task validation at the appropriate integration
point instead of repeating it for every task, unless changed inputs or required
gates justify another run. Keep this in the existing plan, not a new test ledger.
The plan is provisional where impact is not yet known: implementers reconcile
it with actual changes and return wider impacts or scheduling changes here.

## Choose the next work from the unresolved question

Honor the user's explicit selection first, then the project's selected route.
Otherwise, match the needed output to an available skill's description and
operation contract. The defaults below apply when installed.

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

Select one observable increment and solve only its blocking unknowns. Existing
requirements/models/designs/specs can be reused without a fresh authoring pass.
An experiment reports actual observations and limitations; a prototype does not
become production and an AI-generated hypothesis is not stakeholder agreement.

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

Public Issues, Epics, Features and Stories MUST contain understandable requirements,
functional discussion, dependencies and feature completion summaries. Execution authorization
and its approval/revision history, agent handoff and resume checkpoints MUST use the selected
workflow mechanism; never publish them in an Issue body or comment. If the workflow
is unavailable, report the missing persistence or blocked handoff instead of falling
back to the Issue system. Do not force a particular provider or storage product.
Product decisions, supported requirement revisions/status and product
permission/approval behavior remain valid requirement content. Before
any public work-item update, check this semantic boundary and keep execution
context separate; a requirement link does not itself authorize execution.

## Execute and hand off

Carry existing approval and the user's constraints into every stage. Resolve a
pending requirement, design or specification decision before dependent
implementation. Do not ask again when current authorization already covers the
action. A plan, diagnosis, review or installed capability supplies no additional
permission. Push, PR, merge, release, provider writes, credentials and adoption
use their actual owners and separately applicable authorization.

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
At significant milestones restore cleanly and build or run affected tests.
Verify the integrated tip against all required gates. Keep worker, commit,
tip and hosted results distinct even when a later change repairs the tip.

Review the stage result against the stage criteria before
dependent work. Preserve domain findings and uncertainty; an aggregate summary
must not replace the specialist's evidence with the orchestrator's assertion.
Reconcile conflicting outputs with their owner rather than silently choosing
one or widening the change.

During implementation, reconcile the planned checks with the actual diff,
semantics and direct dependencies; confirm necessity before each selected test
execution. Add or narrow conditional checks as actual impact becomes known,
without silently dropping mandatory target gates or accepted acceptance
requirements. Resolve a change to those requirements with their owner. After
implementation, confirm that the required acceptance evidence is complete.
Bug reproduction, TDD and incremental checks may run before or during edits
when they have a concrete purpose; this is not a wait-until-the-end rule. Ordinary prose or whitespace without parsing, schema,
output or behavior effects needs no test solely because an edit, file extension
or path exists. Whitespace affecting those contracts needs relevant checks;
investigate unclear impact before selecting a check. Use the affected existing
cases and supported project commands, preserving mandatory target gates,
security and release obligations.

Large integration, E2E, usability, full installation/upgrade and high-cost AI checks
require a clearly affected behavior/boundary or an explicit user request or accepted
acceptance criterion. Do not expand to full model, installation, upgrade or
E2E matrices by default. A report, handoff, changed SHA or historical example
alone does not select a test. A concise reason in the existing result is enough;
add no reuse receipt, ledger, complete hash inventory or classification platform.

Record prerequisites, environment and actual outcomes. Unit,
fixture or static evidence cannot satisfy a criterion requiring integration,
native, hosted or product execution. Keep failed attempts and distinguish
`passed`, `failed`, `blocked-by-environment`, `not-run`, `not-applicable` and
owner-authorized deferrals. Never turn an environment blocker or deferral into a
pass. Use the target's long-running validation and retry contract when applicable;
do not manufacture an unavailable external execution route.

## Resume and close out

For `resume`, read the checkpoint and current artifacts, repository identity,
uncommitted changes, permissions and selected capabilities. Reconcile completed
work, dependencies, evidence freshness, outstanding approvals and next actions.
Do not restart completed stages or reuse stale evidence without the project's
required proof. Preserve stable IDs/history through the selected record owner.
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
