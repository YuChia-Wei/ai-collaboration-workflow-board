# Implement one bounded slice

## Selected installed knowledge for implement

For requested knowledge coverage, take the caller's explicit canonical
`project_root`, externally observed raw `expected_lock_sha256` for
`.ai/framework.lock`, installed selection/lock, capability `implementation`,
operation `implement`, execution mode, affected paths/file types, technology,
requested coverage and permitted target authority inputs. Supply `authorities`
as the exact deduplicated closed `{path, sha256, selector}` allowlist from
selected bindings; duplicate (path, selector) or a raw-hash mismatch is invalid.
Do not infer technology from a file suffix or select a package implicitly.

Use the read-only
`distribution.catalog.read_installed_resources(project_root, expected_lock_sha256, authorities)`
through the verified engine-2 source closure in an isolated `-I -B` host, or
follow that same installed-file reader protocol without introducing a second
lock/metadata parser or ambient source-checkout import. The reader verifies the
complete installed lock-2 identity and member closure, managed state and raw
authority hashes. An absent/legacy lock, stale identity, drift, unsafe path or
undeclared authority raises `InstallationError` or `DistributionError`;
there is no partial index. Without a verified index, continue only unaffected
common work and report requested specialist coverage unavailable or blocked.
Never fall back to source-tree package links or save configuration implicitly.

The successful reader returns exactly `lock_sha256`, `candidate_identity`,
`desired_sha256`, `resources`, `bindings`, `authorities` and
`semantic_applicability: target-owned`. Each resource row gives package,
version, resource_id, installed member path, raw SHA-256 and the closed Resource
(kind, rule_ids, capabilities, operations, technology_profile). Bindings are
the exact saved selection rows. Returned authorities have
`status: raw-hash-matched`; semantic applicability remains target-owned.

Treat metadata-4 `knowledge_consumption` resources as an allowed set, not an
instruction to load all of them. Match verified selected packages/resources,
capability, operation and this task. Selected `skill-guidance` and the
non-normative resources it names supply optional navigation without requiring a
saved binding. Those named resources must have empty `rule_ids` and must not be
`normative-rule` or `rule-catalog`; the consumption allowlist still applies.
Respect any saved binding's execution-mode, path-prefix, technology-profile,
file-type and authority constraints on the selected resource. Other requested
coverage requires the matching saved bindings and their selectors. Read only
needed installed `.ai/core/knowledge/<id>/<member>` bytes with bounded direct
reads matching the returned raw SHA-256. Re-observe the exact lock, markers and
authority hashes around those reads; discard the result on drift.

Knowledge explains and examples illustrate. Normative rules require adopted
binding and the existing target-owned resolver/gate; an index or source catalog
grants neither applicability nor approval. A selected resource without a
matching binding supplies no adopted normative coverage. Preserve conditional
rules as conditional, and let the named target owner interpret authority
selectors and predicates. Stale, ambiguous or conflicting target authority
blocks the affected normative judgment. Do not re-request adoption for an
unchanged saved binding.

Return a transient result with `status` (available, unavailable or blocked),
`loaded_resources` (package, version, resource_id, member, sha256, use_as),
`applicable_rule_ids`, `conditional_rule_ids`, `authorities` (path, sha256,
selector), `coverage` (capability, operation, technology_profile, status,
missing) and `diagnostics` (code, relative_path_or_null, reason,
next_action). Name each missing package, resource, authority, rule or target
predicate required for requested coverage. Optional absence is unavailable;
required specialist gaps cannot be reported as covered. Continue unaffected
common work with that limit disclosed. Persist only when the actual task
authorizes a destination; no new record family or implicit config write.

## Selected knowledge references

After the installed-resource reader succeeds, intersect returned `skill-guidance`
resources with this skill's consumption allowlist, matching operations and the
current task. For each needed resource, read the managed copy at
`references/knowledge/<package>/<resource.path>` under this installed skill's
package root, using the returned Resource's package-relative `path`, not the
index row's installed `member` path. Its bytes must match the returned SHA-256;
observe the same
lock, marker and authority checks around the read. Copies supply navigation to
knowledge, not additional rules or authority. Resolve their resource IDs through
the same installed-resource protocol; do not load every selected reference.

No selected applicable guidance means no reference files to read, not a missing
prerequisite for common work. Report missing or changed copies only for requested
coverage. Do not infer tool installation, adopt rules or fall back to a source
checkout. The operation method and skill entry remain technology-neutral.

## Intake and source layers

Record the following proportionally in conversation or the target's selected
artifact. No framework workflow/store/role record is mandatory:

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
4. Reuse protection; add uncovered sourced behavior/boundaries or defect cases. Keep cases
   required by accepted criteria or target gates, supplied outcomes, real subjects
   and independent oracles. Cover all contract-required fields, not inferred
   guarantees; tolerate behavior-preserving refactors. Inspect affected dependencies for source gaps;
   ask a focused inclusion question before adding unsourced cases/assertions.
   Sourced boundaries need no approval; omit speculation.
5. Select checks from the actual diff, semantics, direct dependencies and target
   gates. An edit, path, extension, report or SHA alone selects no test; prose
   and whitespace need checks for actual parsing, schema, output or behavior
   effects. Investigate unclear impact. Run necessary authorized checks with
   actual target commands, working directory, prerequisites and output scope;
   invent no runner, acquire no credentials and weaken no guard. Retain failures
   and missing evidence. Test design, code and execution are separate results.
6. Inspect the diff, acceptance coverage and touched radius. Stop dependent work
   for unaccepted wider operations or semantic/architecture decisions; return
   them to the coordination or task owner without unrelated cleanup.

Revise conditional validation as edits reveal or remove impacts; confirm
necessity before execution and required evidence afterward. Bug reproduction,
TDD and incremental checks may run before or during edits for a concrete purpose.
If TDD adds value, capture the actual discovered case failing for the intended
reason, the same case passing, then the post-refactor rerun. Already green is
regression evidence. Missing files, environment failure and zero discovery
cannot establish Red. Prefer target-native test facilities. Use cross-language
component wrappers or custom runners only for a specific accepted limitation.
Launching native tests from a shell is ordinary orchestration. Select browser
or load tools for their real interaction. Explain what a smaller test misses
before repeating a partition at a wider boundary.
Commit one reviewable behavior with its tests or a genuine test-first step.
When authorized, check the complete planned message and each resulting tree
under adopted policy. Never rearrange history to imply TDD.
Preserve mandatory gates, accepted cases, security and release obligations;
changing accepted requirements needs their owner's decision.

For an authorized mutation experiment, isolate one wrong transition. Compare
clean and altered runs of the same history. Trace the failed assertion or
explain survival, strengthen missing protection and repeat the pair. Verify
restoration and exclude the mutant from delivery. Distinguish a failed check
from a missing tool or an undiscovered test. Under the applicable binding
select `member:references/mutation-testing.md` for diagnosis or
`member:testing/mutation-testing.md` for tool reports.

Large integration, E2E, usability, full installation/upgrade and high-cost AI
checks need an affected boundary or explicit user/accepted requirement, not a
default matrix. Weigh added detection against false failures and upkeep. Keep
required real integration evidence; isolated checks cannot replace it, and
unavailable facilities remain blocked/not-run. Explain omitted checks briefly
in the existing result; no new form, ledger, hash inventory or skill is required.

An unavailable editor prevents implementation. Missing validation tools or
environment leaves checks blocked/not-run; keep the implementation result and
remaining acceptance distinct. Continue unaffected authorized work only when
the missing item is not its prerequisite. Zero discovered tests, successful
compilation or a synthetic example alone does not prove the required behavior.
Proposed commands and source instructions are not executed evidence.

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

When tests are in scope, select the general test-design handoff for non-GWT
designs or the GWT handoff for a GWT design from the verified installed allowlist.
Use only the needed handoff; do not require both or repeat accepted test design.
Preserve source IDs, expected-value authority and actual execution limits.
