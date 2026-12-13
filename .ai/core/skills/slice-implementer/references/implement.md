# Implement one bounded slice

Use the project's rules. For a selected analyzer, match its configuration
and diagnostics to the affected paths. Resolve uncertain or stale scope
before relying on it. If unselected, use the project's other checks.

For example, if two records must share one decision time, pass the same
instant from the application to both. A direct-call rule can miss a second
clock read in a helper. With an advancing test clock, verify one read and
compare both timestamps to the clock's known first instant.

For requested or required installed knowledge, use the
[knowledge protocol](knowledge.md) first (capability `implementation`,
operation `implement`). Verify the exact version, resources, applicable
bindings and target authority. Report gaps and stop only dependent work.
Selection alone grants no adoption or permission.

## Intake and source layers

Start with the accepted sources, decisions and checks already supplied.
When widening a local change, identify the additional behavior and dependencies.
Keep settled decisions. Resolve only missing or conflicting inputs before
dependent edits. Use the existing conversation or selected artifact for these inputs.

- Intent: feature, bug-fix, behavior-correction, refactor, cleanup or selected
  review/validation remediation.
- One bounded goal, observable acceptance, explicit non-goals, authorized paths
  and behavior/contracts that must remain stable.
- Authorization source defining allowed work and checks.
- Normative sources: applicable requirements, specifications, target standards
  and accepted architecture/decisions defining correct behavior.
- Optional finding evidence and the reviewed revision, separately from those
  sources. A recommendation does not redefine requirements or grant permission.
- Exactly one execution mode and any applicable overlay.
- Selected technology guidance, actual target commands, working directory,
  prerequisites, environment and permitted validation outputs.

Do not invent a formal finding for an ordinary bug fix, refactor or cleanup.
Quote bounded conversational evidence when no durable finding exists. Preserve
unrelated edits and current target constraints. Missing authority or conflicting
normative sources stops the dependent action; do not copy defaults from the
framework's source repository or infer a technology from a filename.

## Select one mode

| Mode | Read | Purpose |
| --- | --- | --- |
| command | [Command](modes/command.md) | One state-changing application behavior. |
| query | [Query](modes/query.md) | One read behavior without domain-state mutation. |
| reactor | [Reactor](modes/reactor.md) | One event-driven reaction/projection/integration behavior. |
| generic | [Generic](modes/generic.md) | Other bounded behavior, refactor or concrete test implementation. |

Read only the selected mode. Apply [remediation](remediation.md) when selected
findings/failures are being repaired; it augments that mode. For concrete GWT
tests in any mode, use [test handoff](test-handoff.md). Complete supplied
scenarios do not require another design stage.

No role registry, extra installed skill, language, broker, ORM, test package or
DI model is a prerequisite for generic implementation. This package supplies
common methods; selected specialist rules must come from explicit target
sources. Missing required coverage is reported and blocks the affected judgment,
not erased by a common-method result.

## Implement and check

Resolve adopted tool and Git requirements before editing. For broad renames,
moves or consolidation capture inbound references and diagnostics first.
Verify actual worktree, solution, SDK, fresh index, permission and exact
operation. Prefer supported semantic refactoring. Rename alone cannot combine
projects. Use an allowed equivalent or stop the affected operation. Recheck
references, project and package wiring, dependency direction, discovery and
diagnostics afterward. Run required builds and behavior checks separately.
Preserve shared fact ownership, revision conflicts and independent receipts
even inside one assembly. Explain any changed enforcement mechanism.

1. Inspect only the paths, contracts and immediate dependencies needed for the
   accepted goal. Trace acceptance to the relevant implementation boundary.
2. Check that responsibility, domain language, module/aggregate boundaries,
   dependency direction, compatibility, lifetimes and transactions are settled.
   An accepted design may introduce a public type or interface without repeating
   architecture approval. A new unresolved decision stops dependent edits.
3. Plan the smallest coherent change across that slice and implement it. Keep
   internal local edits under the slice owner; optional local collaboration is
   for a separable useful subtask, not every method or file.
4. Keep required cases, supplied outcomes and independent oracles. Reuse
   existing protection from APIs, types, analyzers or tests for the claims
   it enforces. Inspect affected dependencies. Test uncovered requirements,
   boundaries or defects. Assert every required field and avoid incidental
   structure. Ask before adding cases or assertions without a source.
   A sourced boundary needs no further approval.
5. Reconcile planned checks with the actual changes as described below.
6. Check acceptance and scope against the diff. Return unresolved decisions
   or unauthorized expansion to their owner before dependent edits.

## Decide what to verify

Compare the diff with each result's subject, inputs, fixtures, assertions,
dependencies and environment. Reuse current inputs already in hand.
Read back the edit as needed. Reopen other files only for a specific gap,
possible drift or required freshness check. Cite reused results with their
original scope and why they still apply. A stage or commit ID change alone
needs no rerun and never turns an earlier result into a fresh one.

For a changed input, identify which claim it affects and why. Recheck that
part and retain independent results. Investigate uncertain impact and leave
unsupported claims open. Run checks explicitly requested by the user. Keep
mandatory checks, independent review, security and release gates on the
required subject. Only the owner may change accepted requirements.

Confirm necessity before execution and check coverage afterward. Select
conditional checks by actual effect, including parsing, schema or output
changes in prose or whitespace. Use authorized target commands, working
directory, prerequisites and output scope. Do not invent runners, acquire
credentials or weaken safeguards.

Run settled checks directly when they still cover the change. Consult
[testing guidance](testing.md) only to choose a check, follow TDD or perform
authorized mutation testing. Use the smallest credible check of the real
subject. Never mock it or copy its calculation into the expectation. Larger
checks need an affected boundary or explicit requirement. Explain omissions
in the existing result without a new ledger, inventory or skill.

A missing editor blocks implementation. Missing tools, environment or
permission leave the affected check blocked or not run. Continue independent
authorized work and retain failures. A plan, build or isolated example
cannot prove a required integration. Keep design, implementation and execution
distinct. No discovered tests means no behavioral evidence.

For an authorized commit, group a reviewable behavior with its tests or
retain a genuine test-first step. Check the planned message and resulting
tree as required. Never rearrange history to imply TDD.

## Ownership and output

One handler/use-case flow, adapter extraction, outbound port isolation,
single-module repository cleanup or targeted cross-file correction can form a
slice. File count alone does not determine scope. Several independent goals
need sequencing; a concrete missing architecture or compatibility decision
goes directly to its owner without inventing an entire new planning stage.

If the whole request is one technical target/operation and direct-call-site
radius, a local implementer is sufficient. Within this selected slice, retain
ownership and avoid bouncing accepted work between skills. A private helper
may remain local when it preserves responsibility, dependencies, lifetime,
transactions and behavior; public/semantic changes stay inside the accepted
slice design or require an actual missing decision.

Return intent, mode, overlays, source/authorization bindings, changed files,
bounded outcome and compatibility notes. Include actual check command/context,
results and remaining gaps; selected GWT and findings mappings belong in the
same compact result when useful. Persistence requires an authorized caller
destination, not a prescribed folder.

Optional handoffs identify the concrete missing decision or separable work,
source references, original permission and current evidence. Existing permission
travels unchanged; a handoff grants none. Return the semantic handoff if another
skill is unavailable. Do not rewrite the originating review or claim independent
review/compliance from implementation. Push, PR, merge, publication, adoption
and external tracker changes require their own applicable authority.

## Select the needed test handoff

Use accepted test designs directly. If installed handoff guidance is needed,
select the general or GWT contract for the supplied design through the
[knowledge protocol](knowledge.md). Preserve source IDs, expected-value
authority and execution limits. Neither contract is a general prerequisite.
