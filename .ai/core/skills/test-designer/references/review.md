# Review a fixed test design

Use the target's own sources and rules for read-only test review.
Skip the optional reader unless the caller requests installed knowledge or
the target requires it. In that case, follow [the knowledge protocol](knowledge.md)
for capability `test-design` and operation `review` before reading
selected resources. Consult the [topic map](knowledge-topics.md) only for
the relevant question.

## Bind the subject

Bind the fixed artifact path/version and digest, or quote the bounded inline
design. Record behavior sources, IDs, revisions/status, verification goal,
selected coverage, target conventions and actual infrastructure constraints.
A discovery-only question is not a fixed design subject: return the missing
subject or bounded clarification rather than inventing a review result.
Leave the subject unchanged. Finish review before a separately authorized
[design revision](design.md); a later review binds the revised subject.

## Assess the reasoning and selected expression

For each important claim check the specific fault caught, independent expected
result, actual entry sequence and state after refusal. Identify what the case
cannot establish. Question an expensive boundary without a required interaction,
a non-native component harness without a facility gap, or a mock standing in for
the real subject. Changing runner language alone does not narrow the boundary.
Accept a native test launched by a shell and purpose-built load or browser
tools when the interaction warrants them. For a proposed mutation, trace the
wrong result through the fixture to an independent assertion. Clearing empty
history can leave every check green. Report this blind spot as a prediction
unless supplied evidence shows the actual failure.

Compare only the relevant example with the target contract. Its limits,
case IDs and facilities are never review criteria.

- Would [replay](examples.md#boundary-and-replay) or
  [replacement after rejection](examples.md#state-after-rejection) escape a count check?
- Does the [real form](examples.md#form-and-delayed-response) distinguish identity from revision?
- Could an offline source mask a [recovery defect](examples.md#isolated-recovery)?
  Check [racing writers](examples.md#concurrent-first-publication) and
  [interruption](examples.md#interrupted-first-publication) as separate claims.

| Criterion | Inspect for |
| --- | --- |
| Source authority | Agreed, proposed, observed and unknown behavior stay distinct; no invented approval or requirement |
| Traceability | Source revisions and IDs connect criteria, risks, invariants and outcomes to cases or gaps |
| Oracle | Important values, relations, properties and exceptions have independent permitted sources |
| Subject and observations | Cover all contract-required fields; each assertion needs a source, not an inferred guarantee |
| Test level and facilities | The boundary proves its claim; required real dependencies are available, missing or unknown |
| Setup and isolation | Relevant data, identity, time, state, responses, nondeterminism and cleanup are controlled or disclosed |
| Input and failure coverage | Keep cases required by accepted criteria or target gates; cover distinct failures and boundaries; investigate source gaps, ask before adoption; omit speculation and duplication |
| Format fidelity | Expressions preserve accepted behavior and outcomes |
| Handoff | IDs, oracle, setup, boundaries and unresolved decisions survive implementation; no invented results |
| Cost and conventions | Protection justifies false failures/upkeep; refactors preserve contracts; target authority, not examples or runner defaults, supplies rules |

For a business rule, could the calculation pass while the decision is
wrong? Check whether the example preserves the stakeholder's situation,
outcome and reason. For a purely technical property, accept a focused
Arrange/Act/Assert (3A) design if the target permits it and no scenario
or step format is required. Leave step implementation to the implementer.

For GWT or Gherkin, check each Then/And, independent scenario setup and meaningful
primary event or justified sequence. Separate syntax defects from optional
writing advice. For tables, inspect partition meaning, row identity, unknown
cells and any claimed precedence. For state designs, check guards, permitted
and rejected transitions against the source. For properties, inspect the sourced
invariant, input domain, preconditions, observation and counterexample meaning.
Do not assume a familiar property is valid for this product.

An unavailable real dependency limits the integration claim. A mocked substitute
can support only its stated isolated claim. A well-formed test specification,
case count, generated report or green test name is not proof that a useful check
exists, runs or covers the intended behavior. Missing specialist guidance or
conflicting target authority limits the affected judgment, not unrelated review.
Valid alternative expressions or levels may establish the same selected claim.

For [history-dependent claims](history.md), distinguish a
[final-state fixture](examples.md#fixture-or-history) from the necessary
operations on one identity. Check intermediate assertions, preserved earlier
records, prohibited side effects and
source-derived quantities. A correct final-state fixture cannot establish earlier
transitions. Check asynchronous acceptance/wait/completion separately when relevant.
Retain gaps and old results with their actual revisions after a rule change.

## Report findings and limits

For each finding return artifact location, criterion/source, evidence, triggering
condition, impact, severity rationale, uncertainty and a bounded correction.
Distinguish defects, owner questions and optional improvements. Suggested cases
must cite a source or remain explicitly provisional. Return the fixed subject,
sources, findings, criterion-to-design coverage, exclusions and missing inputs.
No findings means none supported in inspected coverage, not acceptance or compliance.

Choose and justify the review classification:
- `self-check` when the reviewer authored or repaired the artifact.
- `review; independence not established` when authorship or required evidence is unknown.
- `independent-review` only with evidenced distinct author, fixed subject,
  read-only reviewer and applicable target independence requirements.

Different prompts/models and a hash alone do not prove independence.
This package mandates no review packet. Preserve target acceptance authority.

## Keep artifact review separate from executable evidence

This operation reviews a design or formal test specification, not test code.
Executable-test review must follow actual calls, verify that the real action
runs and check observations/assertions against each designed outcome/property.
GWT comments, helper names, compilation and a green run alone cannot prove fidelity.
Do not claim such code inspection or execution from design text.

Return an optional handoff for a precise requirement decision, architecture
question or bounded implementation with source, question/correction and existing
permission. No further skill is required merely to finish this review.
A handoff grants no new authority, produces no test result and rewrites no
source requirement. Formal-test design responsibility remains with test-designer;
it does not require a second spec-author stage.

## Example ownership

Review the selected test-design subject, not every source artifact written in GWT.
Check that its oracle traces to accepted behavior and that counterexamples do not
silently change requirements, model invariants or architecture guarantees. Report
those contradictions to the relevant source owner with their affected cases.
Reusing a requirement/model/spec example does not create a new approval or a
mandatory authoring pipeline.
