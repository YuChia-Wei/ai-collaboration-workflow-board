# Design tests from sources and verification goals

Use the target's own sources and rules for test design.
Skip the optional reader unless the caller requests installed knowledge or
the target requires it. In that case, follow [the knowledge protocol](knowledge.md)
for capability `test-design` and operation `design` before reading
selected resources. Consult the [topic map](knowledge-topics.md) only for
the relevant question.

## Establish sources and the verification goal

Bind the behavior, requirement/specification/acceptance IDs and source revision
or status, or the exact conversational source when no document exists.
State the selected subject, scope in/out and what the tests need to establish.
A test design verifies source behavior; it does not author a replacement product
requirement merely to obtain a convenient expected result.

Distinguish agreed behavior, proposals, assumptions and observed implementation.
For characterization work, explicitly label observed behavior and its capture
basis. An observation cannot establish stakeholder approval. Report conflicts
and leave unsupported expectations unresolved. Do not copy the production
calculation or its current output into an independent expectation.
Discovery-only work can return rules, examples and questions without a test set.
For a combined task, reuse the same source IDs and carry unresolved decisions.

## Normalize an existing design when requested

Normalization is a meaning-preserving mode of design, not a new public operation.
Bind the existing artifact/version and authorized scope; preserve accepted IDs,
oracles, source status, explicit Given/When/Then and every important outcome.
Map moved or reformatted content so omissions and material changes are visible.
Do not replace GWT with Arrange/Act/Assert or another notation merely to
generalize the package. Label a proposed semantic change separately and return
unsupported behavior or oracle decisions to the owner. Record what changed,
what meaning was retained, and unresolved gaps; do not claim new execution.

## Reason about the test before selecting its expression

1. Map selected criteria, risks and invariants to existing protection, planned
   cases or gaps. Retain source/case IDs; local IDs must not impersonate ACs.
2. Identify the subject, observable outcomes and concrete failure each case
   detects. Distinct failures, including boundary errors on shared paths, justify cases.
   For a risky guard, name a plausible wrong change and the assertion that
   should fail. Check that the data distinguish it: equality at a cutoff, or
   nonempty state before a refusal that could erase it. Hand off the
   prediction and limits. A mutation run is optional unless required by the target.
3. Bind each assertion to an independent source. Missing or conflicting oracles
   stay unresolved. Cover all contract-required fields, not inferred guarantees.
4. Select sourced partitions, boundaries and failures; reuse adequate checks.
   Inspect affected dependencies for risks missing from the sources; ask whether
   to include them before adding cases/assertions. Sourced boundaries need no
   new approval; omit speculative lists.
5. Choose a credible boundary and repeatable fixture: data, identity, permissions,
   time, responses, isolation and cleanup. Expose nondeterminism and missing facilities.
6. Assert contracts; incidental structure, wording, order or call counts need a
   source requirement. Behavior-preserving refactors should leave assertions valid.
7. Weigh added detection against false failures, execution and maintenance cost.
   Keep accepted outcomes and cases required by accepted criteria or target gates;
   changing them needs their owner. Omit redundancy; self-check coverage without claiming a run.

## Choose a credible and feasible test level

| Boundary | Typical claim | Required distinction |
| --- | --- | --- |
| Domain object or aggregate | Invariants and transitions | Does not establish application wiring |
| Application operation or reaction | Result, orchestration and selected effects | Controlled ports do not prove real adapter behavior |
| API or adapter | Public mapping and boundary contract | Does not automatically prove the whole journey |
| Integration | Actual dependency interaction | Needs the selected real dependency and configuration |
| Journey or cross-context | Coupled behavior across necessary boundaries | Needs the relevant real path and observable outcomes |

These boundaries are options, not required folders or a fixed pyramid. Verify
actual target facilities; declarations and examples do not prove availability.
Keep planned levels separate from executable facilities. Missing infrastructure
leaves required claims blocked/not executable; isolated checks can establish
only their own claims, not replace required integration. Use the smallest credible
fixture, and never mock the subject being verified.

For a larger boundary name the necessary real interaction and what the smaller
one misses. Prefer target-native discovery and assertions for components.
Justify custom or cross-language harnesses by a concrete facility gap.
Shell invocation of a native runner and purpose-built browser or load tools
are ordinary choices for those jobs. Avoid repeating a partition at every layer.

Use short examples unless a table, executable Gherkin or separate spec helps
expose the risk. For each important case hand off the fault it can catch,
the actual entry and sequence, an independent expectation, what must remain
unchanged after refusal and what the case cannot prove.

For an illustration, choose only the relevant question. Example limits,
identities and infrastructure impose no requirements or permission to run.

- Do the data expose a [boundary or replay error](examples.md#boundary-and-replay)
  or [lost state after rejection](examples.md#state-after-rejection)?
- Does the test exercise the [real form and delayed response](examples.md#form-and-delayed-response)?
- Does the claim require [isolated recovery](examples.md#isolated-recovery),
  [competing writers](examples.md#concurrent-first-publication) or
  [interruption](examples.md#interrupted-first-publication)? Each needs different evidence.

## State fixtures and operation histories

Set up a known state for a guard. To verify how that state arises, exercise
the necessary operations on the same identity and observe intermediate
effects. For order, shared records or partial failures, use the
[history method](history.md) and, if helpful, the
[fixture comparison](examples.md#fixture-or-history).

## Preserve existing design during migration

Reuse the existing general or GWT handoff; no new pipeline or record family is
needed. Preserve real failures, environment, risks, deferred cases and original
IDs during formal-spec migration. Replace duplicated rules with source references
only after identifying authoritative equivalent content; keep valuable fixture,
oracle, observation and failure design. A migration must not silently replace
the source business model with a different example model. For a closed schema, put traceability
in an authorized companion rather than adding fields.

Design and semantic review establish planned coverage/consistency, not execution.
Use `spec-compliance-validator plan-validation` for complete criterion/evidence
planning, `review-semantics` for fixed-source semantic assessment, and
`assess-runtime` for authentic target evidence when requested. If CBF is selected,
its structural result comes from `problem-frame-author`'s actual owner operation;
ordinary behavior examples need no CBF conversion. Missing evidence stays missing.

## Express the design in the selected form

Use an explicit target template or adopted format when provided. Otherwise,
choose concise notes or the form that best exposes the rule and uncertainty.
Do not translate a complete supplied design solely to impose BDD or GWT.

Choose a consequential example a stakeholder can confirm. What changes
the outcome, and why does it matter? In Specification by Example (SbE)
or BDD, prefer Given/When/Then to show that decision. Even a one-line
calculation can decide whether an order ships in full. Preserve that
scenario when adding a technical check. Where the target permits it,
Arrange/Act/Assert (3A) alone can cover a purely technical property with
no scenario obligation. Check the source and leave unknown reasons open.

| Form | Preserve |
| --- | --- |
| Concrete examples or GWT | Initial state, primary event or justified sequence, every observable outcome and source |
| Decision table | Condition partitions, row identity, action and sourced result; unknown cells stay unknown |
| State-transition design | State meaning, event/guard, allowed or rejected transition, observable result and invariant source |
| Property-based design | Sourced property, domain and preconditions, generated/input constraints, observation and counterexample interpretation |
| Requested Gherkin | Feature/Rule/Scenario meaning, selected dialect, tags/row IDs and supported expected results |
| Formal test specification | The same design reasoning in the target contract or optional outline, with coverage and execution limits |

A property must express a supported relation or invariant; round trips,
idempotency, monotonicity or commutativity are not universally valid defaults.
State excluded inputs and how a counterexample would be judged. Generator,
shrinking and runner choices remain target-owned implementation concerns.
State diagrams and decision tables must not silently add transition or precedence
rules. Split cases whose setup, event or assertion responsibilities materially differ.
Shared rows remain traceable; a label or case count alone proves no coverage.

When GWT is supplied or selected, preserve concrete Given, primary When and every
Then/And with its oracle. Do not drop a Then while converting to another form.
When `.feature` is requested, expressing the design does not authorize runner
installation, step implementation, parsing or execution.

## Output and implementation handoff

Return source/status bindings, goal and exclusions, design reasoning, selected
level and infrastructure limits, cases/properties/rows, setup/oracle notes,
criterion-to-design mapping and unresolved or deferred work.
Formal test specifications belong here as test-design output; production,
entity and adapter semantics remain with their selected authoring responsibility.
Do not require spec-author to re-author this design before implementation.

Persist only to the caller-selected authorized destination with an available
editor. There is no mandatory test-spec folder, format or record store.
For a requested formal artifact, use the supplied target contract; use
[the optional formal-test outline](formal-test-template.md) only when useful.
Do not reproduce all product specifications inside a test specification.

For separately authorized implementation, carry the design and existing authority
to the implementation owner. Preserve IDs and each expected outcome or property;
request a compact mapping from design/source to actual test identifier,
action/observation/assertions and actual execution evidence/status.
Do not invent future files, commands, discovered tests or passing results.
Implementation, executable-test review, actual execution and target acceptance
remain distinct. An author using [review criteria](review.md) records self-check,
not independent review or specification compliance.

## Feedback from examples

Reuse source/example IDs across requirement, model and system-specification work.
Their GWT wording alone does not require another test-design operation. When the
request is test design, add the necessary boundary, level, data, isolation, oracle
and coverage decisions without replacing accepted behavioral outcomes.

A counterexample may reveal an ambiguous business rule, disputed invariant owner,
or infeasible technical mechanism. Return respectively to the requirement owner,
domain-model designer or software architect with the trigger, evidence and impact.
Keep affected expectations unresolved; do not revise tests or production behavior
merely to hide the contradiction. A handoff carries existing permission unchanged.
