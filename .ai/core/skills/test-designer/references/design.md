# Design tests from sources and verification goals

## Selected installed knowledge for design

For requested knowledge coverage, take the caller's explicit canonical
`project_root`, externally observed raw `expected_lock_sha256` for
`.ai/framework.lock`, installed selection/lock, capability `test-design`,
operation `design`, execution mode, affected paths/file types, technology,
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
instruction to load all of them. Intersect it with the verified selected
packages/resources, saved bindings, matching capability/operation/execution-mode,
path-prefix, technology-profile and file-type selectors, and this task. Read
only needed installed `.ai/core/knowledge/<id>/<member>` bytes with bounded
direct reads matching the returned raw SHA-256. Re-observe the exact lock,
markers and authority hashes around those reads; discard the result on drift.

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

## Select only relevant optional knowledge

Use `knowledge_consumption` in [the package metadata](../skill-package.yaml)
as the exact resource inventory; the topics below are navigation, not a load list.
Within the verified task-selected allowlist, select only what the task needs:

- BDD sources and expression: use the common BDD index for topic selection,
  discovery for rules, counterexamples and unknowns, formulation for precise
  examples and oracles, automation for design-to-execution mapping, and Gherkin
  for requested syntax/expression judgment. The library renewal example is
  optional illustration, never target policy.
- Domain and architecture boundaries: use common
  `member:bdd/architecture-boundaries.md` when choosing what domain, application
  or selected delivery-mechanism examples prove.
- Formal Test Spec: use .NET `member:testing/test-spec-guide.md` for a
  target-selected formal artifact, its product-knowledge boundaries or migration.
- Gherkin files: use .NET `member:testing/gherkin-feature-storage.md` when
  target `.feature` enablement or storage is in scope.
- Mutation evidence: select common `member:references/mutation-testing.md`
  for survivor analysis or .NET `member:testing/mutation-testing.md` for a
  scoped tool example.

Select each .NET guide independently only when its own saved binding and
selectors match. The common boundary guide is optional.
Do not load every BDD topic because a task mentions tests, or require BDD first.
A technical test request with complete sources can proceed directly without
reading the BDD index or any BDD resource.

For an implementation handoff, select the declared
`member:references/TEST-DESIGN-HANDOFF-CONTRACT.md` when general design guidance
is needed, and `member:references/GWT-TEST-HANDOFF-CONTRACT.md` when retaining
GWT-specific step and Then mapping is relevant. Do not require both merely
because both are allowed. No resource choice permits source fallback.
Missing optional knowledge does not prevent common work supported by these
instructions and the caller's sources; disclose the exact unavailable coverage.

## Establish sources and the verification goal

Bind the behavior, requirement/specification/acceptance IDs and source revision
or status, or the exact conversational source when no document exists.
State the selected subject, scope in/out and what the tests need to establish.
A test design verifies source behavior; it does not author a replacement product
requirement merely to obtain a convenient expected result.

Distinguish agreed behavior, proposals, assumptions and observed implementation.
For characterization work, explicitly label observed behavior and its capture
basis; observation does not prove stakeholder approval. Report conflicts and
leave dependent expectations provisional. Unknown expected values are gaps,
not permission to infer the oracle from the implementation being tested.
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
   existing receipts before a refusal that could erase them. Hand off the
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

Use short inline examples unless a table, executable Gherkin or separate spec
earns its upkeep. Pass the fault, actual sequence, independent expectation,
post-rejection observations and blind spot to implementation. For example:

- Submit the real form and read back via API to detect a misbound field.
  Hand-built HTTP bypasses the form. Switch from A to B with equal revisions,
  delay A's response or return 503. Verify identity as well as revision,
  no write to B and no false success. Read both states after failure.
- For a per-task limit of 32 pending blockers count a bidirectional link once.
  At 31 add the 32nd, replay it, reject a distinct 33rd without mutation,
  resolve one and retry. Another task retains its own capacity.
- For recovery (FT-X05) restore to a separate physical database with the
  source still online. Then stop and remove the disposable source, prove old
  credentials fail and new ones continue writing to the restored database.
  Concurrent first publication (FT-X06) and interrupted first publication
  (FT-X07) instead require shared storage and no visible partial data.
  Exercise the race and interruption separately. Neither proves recovery.

## State fixtures and operation histories

Prioritize histories sharing mutable data, whose order changes outcomes, or with
specified partial-failure effects. Identify the precise claim before choosing:

| Design | Subject/action and independent expectations | Claim and blind spot |
| --- | --- | --- |
| Direct state fixture | Construct the specified state; exercise the next real operation; calculate expectations from accepted rules | Isolates the guard/transition from that state; does not verify how earlier operations produced it |
| Executed history | Keep one identity; execute the relevant preceding operations and next action; assert intermediate and final values/effects against independent expectations | Covers accumulated transitions at that boundary; controlled ports still do not prove real adapters or UI |

### Writer/reader pairing across records

Inventory each relevant writer step and the fields/values it leaves in each
record, including temporary zero/disabled values, stale old items and absent
data. Pair it with reader steps and their assumed meaning, authoritative source
and required synchronization point. Prioritize pairs where a writer value can
violate the next reader's sourced assumption, rather than enumerate all operation
permutations. Keep shared record, guarantee, scenario and step IDs.

For each selected pair, source independent expected values from accepted
contracts/cases; current code/output is not the oracle. Exercise the writer then
reader when their interaction is the claim, observing intermediate replicas and
outbound requests. Direct final-state fixtures only prove the reader at that
state. Cover old/new item identities and each authoritative record needed by the
claim; do not infer correctness from a common status label. Missing synchronization
policy or oracle remains unresolved. A supplied upstream guarantee excludes a
trigger only within its supported entry/path/revision coverage; alternate batch
entries and front-end-only restrictions need their own treatment.

Return the pairing design as a caller-selected artifact with method and case/step
IDs so spec-author can reference it without requiring this package for history
authoring. Recheck impacted pairs at changed repository revisions, preserving
original results and distinguishing designed checks from actual execution.

For example, a final-state fixture can hide cancellation failing to release a
reservation: it injects the expected remaining quantity instead of exercising
the cancellation. Execute the relevant sequence and inspect the intermediate
reservation when that is the claim. A single valid state can still suffice to
test a guard refusing a quantity above the available amount. Use an object or
component boundary for local transition claims; include application, persistence
or publication only when those real interactions are the claim. Do not require
every sequence to run through UI or external services.

For each design record target, operations, source-derived expected values,
observations/assertions and excluded claims. Do not copy expected values from
the subject, shared production calculation or captured current output. Separate
setup from actual actions: a helper that injects a final state does not execute
the history. Map rule/scenario/step IDs to actual test IDs, calls and assertions
when implemented, including rejection and preserved earlier records.

When asynchronous processing is relevant, distinguish request acceptance,
waiting and confirmed completion. Source the observations and permitted next
actions at each point; acceptance alone proves no completed quantity change.
Record the completion signal, bounded wait/timeout and unknown outcome without
inventing target policy or replacing a required real interaction with a mock.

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
