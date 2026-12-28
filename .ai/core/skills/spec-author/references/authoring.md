# Specification authoring method

This reference instructs an author. It is not an executable and is never a
claim that the public operation ran. Implemented metadata describes delivered
instruction source, not installation, invocation, verification or acceptance.

## Select the authoring goal

Use the caller's requested output and existing context to select the goal.
System Specification preserves general contracts for a bounded scope, including
data meaning, identity, constraints, pre/postconditions, invariants and rejection
effects. Behavior Scenarios preserves representative concrete histories and may
be authored directly, embedded or standalone. A product behavior manual is the
default human reading view connecting both by business flow, not a third required
copy. Its maintainer and rule/scenario decision owners are target-selected.

For a System Specification, select the relevant contract specialization below
or combine only the needed sections for a broader bounded subject. The three
specializations do not restrict every system specification to one operation.
Neither the generic word "spec", a source filename, code as input nor GWT
wording selects it automatically.

| Requested subject | Selected type | Packaged default |
| --- | --- | --- |
| Concrete normal/rejected histories across operations or events | Behavior Scenarios | [Scenario template](behavior-scenarios-template.md) |
| Scoped general contracts and data semantics across several operations | System Specification | Relevant contract sections below; no forced decomposition |
| One production behavior, use case, command/query or reactor and its contract | production | [Production template](production-template.md) |
| Entity, aggregate or value-object state, identity and invariants | entity | [Entity template](entity-template.md) |
| An inbound/outbound adapter or interface, mapping and failure contract | adapter | [Adapter template](adapter-template.md) |


Formal-test specifications, test-case matrices, fixture/oracle and assertion
design belong to `test-designer`. Observable contract examples, including GWT,
may be authored here; their format does not make them a test-design artifact.
Preserve existing test-design identities and references
when they explain system acceptance; do not author or redesign those artifacts
as an incidental part of a system specification. Requirements, problem frames
and compliance verdicts remain distinct outputs. Explicit skill selection with
a conflicting artifact request needs bounded clarification, not silent routing.
Do not impose a multi-skill pipeline or create a second artifact without a need.

Honor explicit skill and artifact choices. If they conflict, or the type cannot
be determined, resolve that bounded ambiguity before drafting an assumed type.
An unresolved architecture choice need not prevent the caller's explicitly
proposed draft: retain the choice and continue independent sections. Do not
invent aggregate ownership, responsibilities or dependency direction.

## Inputs, source binding and format

Identify the authoring goal, bounded subject, requested `draft` or `normalize` operation,
existing authorization, requirements/decisions, intended audience, applicable
target rules and available evidence. `draft` creates the selected artifact;
`normalize` reads and reshapes an existing artifact within its accepted edit
scope while retaining semantic meaning.

For material claims, carry reference and available revision/version/section,
source requirement/rule/scenario IDs, and approval or observation status. Keep
user-supplied facts, extracted observations, assumptions/proposals and unresolved
choices distinct. A user statement is not automatically an approved contract.
Recovery from a fixed code revision is a static inference, not an executed
observation. Runtime observations bind the actual revision/artifact, environment,
operation or command and log/result location. Do not invent missing normative
sources or imply either form of implementation evidence establishes intent.
Record conflicting sources with their affected claims and the owner/evidence
needed. Preserve existing IDs; mark any new local draft labels as such.

Use the caller-selected template and, when supplied, the exact target schema
and version. Preserve permitted fields, required structure, types, enum values,
naming and cross-references. Do not add arbitrary metadata or handoff fields to
a closed format. Keep source/uncertainty notes alongside it when necessary.
If a required schema, rule or source is inaccessible, state that limitation;
do not claim conformance or invent a substitute contract. Complete a provisional
prose draft only when that fits the requested scope.

Without a selected target template, use only the relevant packaged prose
template. It is optional guidance and does not prescribe a JSON record family.
Unknown fields stay explicitly unresolved; avoid filler, invented measurements,
undecided implementation types or silently assumed technology conventions.
Target-specific details require actual target evidence. This common package
bundles no .NET, persistence, messaging, API-versioning or test-framework
specialist contract; disclose missing requested coverage rather than treating
it as reviewed or creating a new architecture choice.


## Keep acceptance and observation independent

`accepted` means the designated target owner has accepted that behavioral claim
for its stated scope; retain the decision reference. `observed` means a runtime
result was actually seen with traceable execution evidence. Static code reading
is `inferred-from-code`, with revision and inspected symbol/path, never a claim
that the path ran. Exploratory/proposed and conflicted claims retain their status.
These are separate axes: an accepted expectation may coexist with a matching or
conflicting observation. Event terms such as request accepted or confirmed
completion describe lifecycle points, not owner approval of the specification.

For recovery, use the outline's observation record even without a normative
contract: retain before/after values, documents and apparent next-action guards
with the evidence method and limitations. Leave expected values and legal-next-
action claims unresolved unless independently sourced. When a contract exists,
keep its expected row and the observed/inferred row separately linked by step ID;
do not overwrite either to make them agree. A missing observation is not a failed
expectation, and a code inference is not runtime confirmation.

## Use accepted design without inventing it

Bind accepted designer outputs by identity, available revision and decision
status alongside the requirements. Carry their responsibilities, dependency
direction, invariants and selected contracts into the appropriate specification.
A complete accepted design does not need another designer invocation merely
because specification authoring starts. Ask only about a material gap or conflict.

If no new design has been selected, an explicitly requested provisional draft
may cover supported behavior and mark design-dependent sections unresolved.
Separate observations, proposed mechanisms and accepted decisions. Do not choose
aggregate ownership, transport, persistence, concurrency or failure policy to
fill a template. Identify which missing decision blocks which contract.
A proposed alternative remains proposed until the relevant target owner accepts it.

Preserve system verifiability: state observable acceptance, including relevant
refusal/failure outcomes, and link existing test-design IDs where available.
Do not remove expected results when transferring formal-test ownership.
Missing test design is an explicit gap if needed, not a reason to invent a test
plan, implementation fixture or execution result within this operation.

## Develop the selected contract

For **production**, describe the externally meaningful behavior, trigger/actor,
inputs, preconditions, outputs, postconditions and failure outcomes. Bind each
rule to its source. Identify state changes, collaborators, events and effects
only where accepted. Record atomicity, concurrency, replay/idempotency and
ordering semantics when relevant and supported; leave unknowns explicit.
Business behavior is the subject, not a guessed handler/class naming scheme.

For **entity**, distinguish identity, attributes and value constraints from
lifecycle invariants and allowed transitions. Specify operation preconditions,
postconditions and invalid-transition outcomes. Reflect accepted ownership
and relationships without treating a reference as aggregate ownership. Equality,
immutability, persistence and concurrency choices are target-owned; include
only those relevant and supported.

For **adapter**, state the boundary/direction, consumer and provider, protocol
or entry points, request/response or message contracts, mapping to/from domain
behavior and error mapping. Record applicable validation, authentication,
authorization, retries, cancellation, timeouts, idempotency and observability
constraints with their sources. Separate transport failures from business
rejections. Do not smuggle domain rules into an adapter or invent a route,
status code or credential policy.

For **Behavior Scenarios**, select representative sourced normal and rejection
histories relevant to the requested scope, including an event-driven history when
that is the subject. Reuse the scenario outline directly; do not create an
unrequested system spec or force every history through all three specializations.
Keep absent contracts and unsupported branches explicit. A single rejection
request needs only that sourced case, not a success-path quota.

For all goals, preserve accepted scope, domain terms and target content.
Do not add requirements solely to fill the default outline. Record genuine
non-applicability with a reason where useful. During normalization, preserve
IDs, source links, invariants, exceptions, approval states and existing open
questions. Distinguish editorial changes from semantic changes; do not resolve
contradictions, move records or broaden coverage as an incidental rewrite.

## Rules and cross-operation examples

State general rules independently of the examples that illustrate them: quantities,
state meanings, pre/postconditions, invariants and refusal effects. A contract
includes failure behavior. SBE examples explore or illustrate that contract;
Gherkin is an optional expression, not approval or execution evidence.
Do not impose DbC notation or a global format; express the accepted contract
in the target's language and selected schema.

For any authored history, retain the same business identity across operations.
Preserve existing scenario/decision/step IDs; use explicitly local IDs only where
needed and permitted by the target format. Link decisions to rule IDs and source
revision/status. Show before state, operation and inputs, completion point,
after state/effects, retained earlier records and the next permitted operation.
Include a rejected branch and unchanged effects when sourced and relevant;
leave unspecified side effects unresolved. Where a display label hides different
guard values, expose the quantities/conditions deciding the next action.
Derive expected values from sourced rules or an accepted specific case, never
from implementation output.
For asynchronous behavior, only claim the observation point supported by the
target's contract; request acceptance is not necessarily completed behavior.

Discovery works in both directions: a general rule can yield examples, and a
concrete example can reveal a missing requirement or clarify one specific case.
When target authority permits, an accepted example establishes that case even
before a general rule is written. Bind its acceptance and scope; do not infer
a universal rule, neighboring outcomes or architecture from it. If examples and
rules conflict, retain both claims, affected IDs and confirmation states for the
target-designated decision owner; neither form automatically overrules the other.

Keep owner acceptance, exploratory proposals, code inferences, runtime
observations and conflicts distinguishable using the independent records above.
An example exposing unknown policy returns a precise question to its rule owner;
an accepted scenario can be reused directly without re-authoring or a new
approval stage. Identify who may edit the rule, scenario, test design and result
under target authorization; authorship itself confers no approval. A proposed
rule change lists affected scenario/step IDs, expectations, designs and evidence
links before the authorized owner changes the contract. Preserve earlier results
with their original revisions rather than relabelling them as current proof.

Use the product behavior manual as the default human reading view: follow the
business flow and link its System Specification contracts and Behavior Scenarios.
Short scenarios can be inline; standalone histories use the portable outline and
reference authoritative contracts instead of creating a second general-rule owner.
A scenario-only request can return that complete document without another file.
Use the outline's optional flow index, keeping missing entries explicit.
This works with spec-author alone; link existing artifacts without
rewriting them. For large legacy Test Spec collections, index them in place first.
Migrate on touch within authorized scope, prioritizing cross-operation flows,
shared quantities and order-sensitive behavior. Preserve case IDs, versions and
evidence links; a useful reading entry does not require a bulk migration.
Name its maintainer and update links if authorized relocation is needed.
A closed target schema uses permitted companion notes, not invented fields.
Test-designer adds only missing verification decisions (boundary, data, oracle,
observations and coverage); implementation and actual results retain their owners.

## Cross-step guarantees and replicated facts

Use the [scenario outline](behavior-scenarios-template.md) for optional guarantee,
replica, step-map and disposition fields. The judgments below also apply with a
target-selected format.

An accepted guarantee supports bounded static exclusion when fixed-revision
`path:line` evidence covers every claimed entry, its guard dominates the effect,
and the condition excludes that trigger. Label static reasoning separately from
runtime observations. Policy alone, front-end-only controls, an unaccepted
inference or an untraced bypass leaves reachability unresolved. Explicit route
exclusions describe business scope, not universal impossibility; preserve
supported alternate-path defects.

Authority over a replicated fact may change by step. Temporary zero/disabled
values and absent data can have different meanings; source those meanings and
synchronization responsibilities rather than infer agreement from a shared
label. Keep current/inferred values separate from independent expectations.
For verification, cite a supplied `test-designer design` writer/reader pairing
artifact and case/step IDs. That semantic handoff preserves standalone authoring;
it requires no other package resource.

Follow target-selected representation authority; a table governs only its own
derived diagram by default. On repo revision drift, recheck affected steps and
guarantees. Bounded protection needs its coverage, non-defect needs justification,
and fixed-at-version needs evidence; preserve previous results at their original
revisions.

## Inspect and deliver

Read the result against the selected sources and target template. Check
internal consistency, input/output and state semantics, traceability, retained
scenario IDs, unresolved choices and the selected artifact type. Describe
only inspection actually performed. A coherent draft or parseable document
is not schema validation, executed test evidence or specification compliance.

Return the complete selected draft, type/rationale, source bindings, assumptions,
open decisions and coverage limits. For normalization, include material changes.
State actual delivery location: conversation-only, successfully written path or
unexecuted path suggestion. File writes require a caller-authorized destination
and the target's write controls; inspect existing content, preserve unrelated
edits and avoid collisions. No hidden framework path or store is required.
If writing is unavailable, return the artifact and disclose that it was not
written. Do not rewrite adjacent artifacts to match a suggested layout.

Only hand off when a distinct needed output or owner decision remains. Reuse
the selected artifact/location, accepted decisions, source bindings, open
questions, authorization state and requested next output. Optional future
implementation or test work is not an authoring prerequisite. Another skill's
document cannot supply missing stakeholder approval, and authoring itself
grants no implementation, test execution, review or compliance authority.

## Selected methods and feedback

For requested optional knowledge follow [the installed protocol](knowledge.md)
with capability `specification` and operation `draft` or `normalize`. BDD
formulation supports precise observable examples; DDD discovery/tactical guidance
helps interpret and express accepted language, responsibility and invariants.
Read only needed allowlisted resources. These methods do not authorize choosing
new aggregates, transaction owners, business rules, persistence or failure policy.

If an example contradicts a requirement, preserve the conflict for its requirement
owner. If accepted state or invariant ownership is unclear, identify the domain
model question; if the mechanism cannot honor the contract, identify the software
architecture question. Complete unaffected sections with explicit status instead
of silently changing accepted behavior. Test levels/data/isolation/oracle machinery
remain test-design work, using the same source/example IDs and original authority.
