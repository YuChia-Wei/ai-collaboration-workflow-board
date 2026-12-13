# Test Spec Guide

## Applicability

This optional .NET reference applies only to the target-selected architecture,
providers and adopted test rules. Examples do not install packages, select an ORM,
broker or Event Sourcing, create fixed project paths, or prove execution. Preserve
per-domain persistence decisions and the target-selected GWT contract; BDDfy and
mocking packages remain separately selected.

This optional guide describes a target-selected formal-test specification. Use the
target's requested artifact, adopted GWT rules, template and configurable document
root. Example `.dev/specs` paths are conventions, not required storage bindings.

For the adopted profile, use [test standards](test-standards.md) section 3.1.
Keep the business decision, reason and observable outcome in a concrete
Given-When-Then example. Carry named steps into implementation. Purely
technical checks may use 3A where no scenario or step requirement applies.
Use Case and integration scenarios default to BDDfy unless the team explicitly
opts out. See [Gherkin feature storage](gherkin-feature-storage.md) for when
to use optional `.feature` files.

## 1. When to Create a Test Spec

Create or retain a formal Test Spec for a concrete target or handoff need:
for example, an adopted document requirement or a verification plan whose risk,
fixture/environment, method, oracle, coverage and deferred cases need durable
shared review. BDD/TDD, new use cases, multiple branches or cross-context flows
do not by themselves require a separate formal file. Concise test-design notes
can suffice. Preserve a useful existing formal design instead of discarding it.

## 2. Relationship to Product Knowledge

System Specifications own scoped general contracts, data semantics, invariants
and rejection effects. Behavior Scenarios own sourced representative histories,
including object identities, quantities, documents and next legal actions across
operations/events. `spec-author` can author either goal directly. Short scenarios
can be embedded; the product behavior manual is the default human reading view
linking both. No mandatory duplicate files or authoring sequence follows.

`test-designer` adds the engineering verification decisions: risk, boundary,
level, data, method, independent expected values and observations. Implementation
adds real calls/assertions; execution supplies authentic results with revision
and environment. These remain traceable separate claims, never a pass inferred
from a specification or example.

When normalizing an old Test Spec, classify content paragraph by paragraph.
Reference an authoritative equivalent for duplicated product contracts only;
retain useful data, oracle reasoning, risks, failure observations, scenario IDs,
coverage gaps and original evidence links. A missing equivalent remains explicit
for the designated decision owner, not deleted or promoted into an accepted rule.
Preserve old evidence against its original revision when expectations change.

## 3. Filename Recommendations

- `[use-case].test-spec.md`
- Examples:
  - `place-order.test-spec.md`
  - `decrease-stock.test-spec.md`
  - `ship-order.test-spec.md`

## 3.1 Directory Recommendations

Classify domain-local test specs by their test target:

- `.dev/specs/tests/<domain>/aggregate/<aggregate-name>.test-spec.md`
- `.dev/specs/tests/<domain>/use-cases/<use-case>.test-spec.md`
- `.dev/specs/tests/<domain>/integration/<target-name>.test-spec.md`

The following categories are optional and should be created only when they have actual content:

- `.dev/specs/tests/<domain>/app-services/<service-name>.test-spec.md`
- `.dev/specs/tests/<domain>/domain-services/<service-name>.test-spec.md`

Do not force cross-bounded-context flows or complete journeys under a single domain:

- `.dev/specs/tests/cross-domain/<flow-name>.test-spec.md`
- `.dev/specs/tests/e2e/<journey-name>.test-spec.md`

When a requirement directly provides or explicitly requests a `.feature` file, or the target profile uses a Gherkin runner, place the corresponding official file under:

- `tests/Features/<domain>/<use-case>.feature`
- `tests/Features/cross-domain/<flow-name>.feature`
- `tests/Features/e2e/<journey-name>.feature`

## 4. Recommended Sections

```markdown
# <Use Case> Test Spec

## Goal, scope and sources

<Verification goal, included/excluded behavior, requirement/contract IDs,
source revisions and acceptance status; unresolved authority remains explicit.>

## Design reasoning and test level

<Risks, selected boundary and primary level, method and real/controlled
interactions. Explain what the selected checks can establish.>

## Cases, data and independent expectations

| Case / scenario / step ID | Source rule and independent expected value | Setup / data | Action | Expected observable outcome |
| --- | --- | --- | --- | --- |
| <preserved ID> | <sourced value, not production output> | <state / fixture needs> | <operation or justified sequence> | <outcome> |

## Scenarios and technical checks

<Retain the adopted GWT form, all supplied outcomes and source/case IDs.
Identify the property for a technical check. A rejection-only scope does
not require inventing a happy path.>

## Planned observations

<Map each expected outcome to the designed observation/assertion and independent
oracle. Distinguish direct state setup from actually exercising preceding steps.>

## Implementation and execution status

<Not implemented / not run unless actual evidence is supplied. Keep real test
IDs, action/assertion locations, revision, command, environment and original
results separate from planned coverage; retain failed, blocked and skipped states.>

## Notes / Deferred Cases

<Coverage gaps, exclusions, facility limitations, unresolved questions and owners.>
```

## 5. Scenario-Writing Rules

Every scenario must define at least:

- Given: Precondition state and test data
- When: The triggered use case, command, or event
- Then: Observable results

Then may include:

- Aggregate state
- Domain event
- Integration event
- Returned DTO or result
- Error or failure branch

## 6. Test-Level Labels

Record the primary verification level in each test spec:

- `unit`
- `application`
- `integration`
- `contract`
- `end-to-end`

Common mappings:

- `aggregate/` -> `unit` or `application`
- `use-cases/` -> `application`
- `integration/` -> `integration` or `contract`
- `cross-domain/` -> `integration` or `contract`
- `e2e/` -> `end-to-end`

A test spec may have primary and secondary levels, but it must identify one clear primary level.

## 7. Distributed-System Details

When a use case involves cross-bounded-context or MQ behavior, also record:

- Trigger event or command
- Expected integration contract
- Idempotency concerns
- Retry or duplicate-delivery concerns
- Eventual-consistency expectations

## 8. Relationship to Skills and Workflows

- The target-selected test-spec root is the documentation owner for test intent; `.dev/specs/tests/` is an example.
- `test-designer` designs verification cases/scenarios here from requirements or specs; product Behavior Scenarios retain spec-author ownership.
- `test-designer` should also return a recommended storage category such as `use-cases/`, `integration/`, or `cross-domain/`, subject to the target's selected layout.
- Subsequent test generation or implementation creates a `.feature` file only when an enablement condition applies, and places it under `tests/Features/` rather than `.dev/specs/tests/`.
- `.dev/specs/tests/` should preserve assertion notes, coverage gaps, traceability information, and non-Gherkin supplementary details.

## 9. Minimum Definition of Done

A selected test spec must cover its actual requested scope:

- Bind the actual behavior authority: requirements, accepted contracts or accepted
  specific examples where target authority permits; missing/conflicting sources
  remain unresolved for the designated decision owner.
- Identify risk, selected boundary/primary verification level, data, method,
  independent expected-value sources and meaningful observations.
- Preserve scenario/case IDs, traceability, explicit exclusions and deferred cases.
- Keep implementation and execution references/status separate from design.

There is no fixed happy/failure quota. A request to verify only one rejection
condition can deliver that complete design without inventing a normal case.
Include sourced alternatives needed for the accepted scope; an isolated guard
case cannot establish the cumulative history that its setup bypasses.
