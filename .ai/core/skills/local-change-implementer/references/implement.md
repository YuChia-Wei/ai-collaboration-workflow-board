# Implement one local change

Use the project's rules. For a selected analyzer, match its configuration
and diagnostics to the affected paths. Resolve uncertain or stale scope
before relying on it. If unselected, use the project's other checks.

For example, if two records must share one decision time, pass the same
instant from the application to both. A direct-call rule can miss a second
clock read in a helper. With an advancing test clock, verify one read and
compare both timestamps to the clock's known first instant.

For requested or required installed knowledge, use the
[knowledge protocol](knowledge.md) first (capability `local-change`,
operation `implement`). Verify the exact version, resources, applicable
bindings and target authority. Report gaps and stop only dependent work.
Selection alone grants no adoption or permission.

## Confirm the semantic radius

Start from the accepted behavior, its source and existing authorization.
Reuse settled decisions and supplied checks within their scope. Resolve
only new gaps or conflicts. Permission to edit does not define behavior.
Identify one primary class, object, method, local symbol or query, the
operation, permitted files, direct dependencies, callers and immediate tests.
Preserve unrelated work and the accepted architecture.

Suitable operations include extracting a method, renaming a local symbol,
fixing bounded logic, simplifying an object interaction or adjusting a local
SQL/ORM implementation. A behavioral fix needs its intended behavior stated;
otherwise preserve behavior. Do not combine independent goals.

Several direct call-site files do not force a slice. A private implementation
helper type can remain local only if it preserves accepted target, radius,
behavior, responsibility, dependency direction, lifetime and transaction
boundary. A new type's existence or line count alone decides nothing.

Adding a public/domain type or interface, or changing an existing public contract,
responsibility, dependency, lifetime or transaction boundary, belongs to a bounded
slice under an accepted design. A method-level fix inside an existing public type
may remain local when it preserves those contracts and boundaries. Missing or changed
architecture, compatibility, module/aggregate or business-language decisions
need their owner's decision before dependent edits. Public DTO/API/event or
ubiquitous-language renames are not local symbol renames. Broad namespace
restructuring, cross-module behavior and multi-aggregate cleanup exceed this
local method. Before a wider edit, carry the changed boundary, accepted
decisions, existing permission and affected checks to the slice owner.
Continue there only if the scope and permission cover the wider work.
Resolve any conflict with an explicit skill choice before switching.

When the target, operation or radius is unknown, resolve that bounded question
first. An unexplained runtime failure may need diagnosis before choosing a
repair; a diagnostic finding does not grant implementation authority.

## Execute the smallest coherent edit

Check adopted tool and commit rules. For a rename or move verify operation,
root, solution, permission and current index coverage. Prefer a supported
semantic edit and compare references and diagnostics before and after.
Report missing required capability and stop its dependents. Use an allowed
equivalent only when it preserves the checks. A stale graph or a clean IDE
inspection cannot establish completeness. Reassess assembly changes as a slice.

1. Inspect the target, direct uses and relevant tests. Use applicable
   target-owned rules and only explicitly selected technology guidance. This
   package provides no ambient language, ORM, DI or test framework baseline.
2. State what changes and what behavior/contracts must remain stable. Identify
   hidden side effects, lifetime, transaction or data-semantics risks before
   treating a seemingly small edit as local.
3. Apply the single operation and required direct call-site changes. Prefer an
   applicable IDE refactoring if available and permitted; review its actual
   edits. Do not treat a tool's success as proof the radius stayed bounded.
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

## Return the result

Report target/operation, expected behavior source, actual files/direct call
sites/tests touched and why they fit the radius. State compatibility and any
prevented expansion or unresolved decision. For each relevant check include
actual command/context and result, or precise not-run/blocked/deferred reason.
Preserve failures beside later results. A proposed regression, compilation or
zero discovered tests is not proof of changed-behavior coverage.

Keep output in the conversation or a caller-selected authorized destination.
No workflow, rule packet, record store or other installed skill is required
by this method. Pass scope, sources, reusable results and permission to the next
owner. Ask for renewed authority only when needed. A local implementation
result is not independent review or specification compliance, and it grants no
push, PR, merge, publication or target decision authority.
