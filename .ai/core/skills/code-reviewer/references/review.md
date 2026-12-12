# Common review method

## Selected installed knowledge for review

For requested knowledge coverage, take the caller's explicit canonical
`project_root`, externally observed raw `expected_lock_sha256` for
`.ai/framework.lock`, installed selection/lock, capability `review`,
operation `review`, execution mode, affected paths/file types, technology,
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

## Establish the subject and authority

For a structural change compare references, project membership and diagnostics
on both sides. Check the adopted operation, worktree, solution, index coverage
and permission before relying on provider evidence. Missing mandatory evidence
stays open. Tool counts, analyzer loading and IDE inspection do not prove a
build or preserved behavior. Check changed Git references in each relevant tree.

Identify the requested files or diff, its base and reviewed revision when available,
and any uncommitted content. Record included and excluded scope, intended behavior,
acceptance criteria and relevant target decisions. When there is no Git revision,
identify the supplied artifact and its observed version or content. Do not invent a
fixed subject from a moving working tree. If content changes while reviewing,
separate the observations and recheck affected conclusions before reporting them.

Read enough surrounding code, callers and dependencies to understand the changed
behavior and its impact. Separate existing defects from regressions introduced by
the change. For implementation guidance, check whether the proposed steps would
preserve the supplied behavior and constraints; do not claim code was executed.
Ask only for missing information necessary to judge an affected behavior, and keep
unaffected review work bounded to the evidence available.

Use the caller's requirements and applicable target-owned rules within their stated
scope. Identify their source and currency before claiming compliance. Conflicting,
stale or missing authority stops the affected rule checks; state the gap without
silently substituting a framework preference. A defect supported directly by visible
behavior or a supplied contract may still be reported with that evidence, without
claiming unresolved rule coverage. Apply DDD, CQRS, Event Sourcing, an ORM, a broker
or any other architecture choice only where the target has adopted it.

## Select and disclose coverage

Apply this common method to every reviewed partition. Distinguish the technologies
and architecture methods present from the specialist checks actually available.
A file extension, installed framework or successful build does not supply specialist
review. This package includes no technology extensions, including no .NET extension.
When requested specialist coverage is unavailable, name it explicitly and preserve
any target-required acceptance blocker. Do not interpret missing coverage as a clean
specialist result. Separately supplied target guidance may inform visible-contract
review; do not present it as an extension shipped by this package.

## Trace behavior and credible failure paths

For each material changed path, trace input, validation, state transitions, side
effects and observable outputs against the intended contract. Examine empty,
invalid and boundary inputs and whether failure leaves a recoverable state. Follow
error propagation, cleanup and resource lifetimes through the actual control flow.
A feasible trigger and consequence matter more than a suspicious isolated line.

Follow affected API/data consumers and ownership boundaries far enough to assess
compatibility. Check defaults, serialization, version or format dispatch, optional
fields and changed invariants where relevant. Distinguish a documented breaking
change from an accidental incompatibility. For stateful or asynchronous behavior,
reason about ordering, concurrency, retry, cancellation, duplicate delivery and
idempotency where those paths exist; avoid inventing an environment the code does
not use. Check which participant owns transaction completion and whether partial
failure can duplicate effects or lose acknowledged work.

Examine authorization and trust boundaries, sensitive-data exposure, input handling,
resource exhaustion and performance costs when the reviewed scope supports them.
Show a plausible input, actor or workload and affected path for the claimed impact.
A bounded review does not establish exhaustive security or performance coverage.
Evaluate material maintainability risks through concrete consequences such as a
broken ownership boundary or inconsistent duplicated behavior. A different valid
design, unfamiliar library or style preference is not itself a defect.

## Bounded Domain Behavior Review

When the requested subject contains a domain model, inspect these paths against
accepted target rules; this checklist does not adopt DDD or a .NET profile.
Use the selected knowledge protocol for specialist rule coverage. A method name
or analyzer diagnostic alone does not prove semantic enforcement.

- Follow caller-side `Can*`/`Is*`/`Has*` checks into the command. Does the command
  enforce the same precondition on every entry path, including direct/batch calls?
- Locate each predicate/calculation's owner: entity/child/value object for owned
  rules (including supplied external values), policy for cross-owner decisions,
  validator for request shape and Query for display-only calculations. Does the
  application visibly acquire external facts, or does a selected domain service
  use an explicit port without hiding I/O inside an entity?
- Check external mutation routes, collection aliases and mutable children. Does
  the root protect aggregate invariants while children enforce local rules?
  Do immutable facts and every construction path preserve valid state, including
  any `init` usage, rather than relying solely on `required` or access labels?
- Follow every failure after the first mutation. Can a later child/input/event
  check leave root/child state or pending events changed? Postcondition exceptions
  and transactions do not automatically roll back the in-memory object.
- Identify the fact each time value describes. Does the application observe
  now once at that fact's decision point, share it with its events, and reuse
  the saved time on replay? Check effective dates/timezones and technical audit
  stamps against their separate meanings.
- Compare repeated status lists and predicates. Do names/comments match behavior,
  and do apparently equivalent predicates have one meaning without divergence?
- Inspect finite transition tables against all supported source states, including
  accepted, rejected and specified no-op outcomes, state/child/event assertions
  and duplicate/missing-row detection. Expected outcomes need accepted rules.
- Trace reconstruction through a dedicated validated snapshot/constructor/replay
  entry. Reject invalid identities/defaults, partial required state and usable
  failed instances. Check historical compatibility separately from current
  creation eligibility, no new effects/events and no public-setter bypass.

Report only supported defects with the triggering path and impact. A legitimate
alternative design, unavailable selected coverage or an unresolved business rule
is not automatically a finding. No speculative analyzer mapping is required.

## Check upstream guarantees before judging reachability

A supplied cross-step guarantee can rule out a trigger only when its accepted
business/backend contract and supporting enforcement evidence cover the actual
entry, path, conditions and reviewed revisions. Cite its guarantee ID, owner
acceptance, evidence and invalidation conditions. For a bounded static exclusion,
bind the owner-accepted guarantee to a fixed revision and cite `path:line` for every covered entry's guard and effect. Establish
that each guard dominates the effect (every route to it passes the guard first),
its condition matches the claimed trigger, and no covered bypass remains. Label
this a static conclusion; runtime verification requires separate observed evidence.
Policy alone, merely locating a guard, front-end-only control, missing owner
acceptance, mismatched conditions, unknown versions or an untraced entry leave
the dependent reachability claim unresolved. Retain uncovered batch/alternate
paths and their supported defects or risks separately.

If an accepted business scope expressly excludes a route, report a scope
exclusion, not universal runtime impossibility. Where a supported guarantee
actually excludes the trigger in scope, revise that finding accordingly; retain
a remaining defense gap only when it has a meaningful supported consequence.
Do not assign automatic severity labels or suppress real failures on other paths.
A disposition of protected elsewhere describes bounded protection, not always
safe. Non-defect needs a contract/path justification; fixed-at-version needs
actual correction/verification evidence. Record the case/step, guarantee ID,
revision and recheck condition; new revisions keep their own conclusions while
prior results remain attached to their original subject.

## Evaluate tests and other evidence

Look for a fault the case would miss. Challenge a live claim supported only by
a mock, a form claim tested by hand-built HTTP, or an expectation computed by
the subject. Check state and effects after rejection. Ask which real interaction
requires an expensive boundary. Changing runner language alone leaves the
boundary intact. Check a cross-language component wrapper or custom harness
has a concrete constraint, while allowing native tests launched by shell and
purpose-built browser/load tools. Confirm any claimed Red was discovered and
failed for behavior before the same case went green.

An empty starting history can hide a destructive refusal. Check that fixtures
make the claimed fault observable. For mutation evidence compare the selected
change, clean baseline, failing assertion and restoration. Flag unexamined
survivors, missing cases and timeouts presented as assertion failures.
Keep review read-only. For selected guidance use `member:references/mutation-testing.md`
for diagnosis or `member:testing/mutation-testing.md` for tool results.

Compare tests with observable behavior and contracts: relevant assertions, failure
cases, isolation, boundary inputs and gaps. Follow helpers and step definitions into
actual setup, action and assertions; test names and comments are insufficient.
When the target supplies Given-When-Then scenarios, map each precondition, action,
expected outcome and data row to the implementation and assertions. Check that the
test can fail when the claimed outcome is broken, and that skipped or mocked paths
are not presented as evidence of required real execution.

Treat tests, analyzers, indexes and searches as evidence that supports reasoning.
Record the subject, environment and actual outcome of any supplied or authorized
execution. Static inspection is not a test pass. Reused output needs evidence that
its subject and relevant conditions still match; otherwise label it historical or
unverified. An empty search result is not proof of absence: confirm material claims
against the relevant source, manifest or contract and disclose inaccessible scope.

Run code, install dependencies, access credentials or perform external actions only
when separately permitted by the task and target rules. Review alone grants none
of those actions. If execution is unavailable or unapproved, give the supported
static conclusion and the precise evidence needed to resolve remaining uncertainty.
Preserve failed, skipped, interrupted and unavailable outcomes honestly.

## Return findings and limitations

Return actionable findings ordered by impact, with a stable local label for each
finding when useful. Every finding should identify:

- A precise file/location or supplied artifact section, and whether it is new or
  pre-existing relative to the reviewed change.
- A feasible trigger, observed or reasoned failure, and user or system impact.
- The supporting code path, contract or execution evidence; clearly distinguish
  an observed fact from a static inference or unresolved hypothesis.
- Severity and confidence, with the assumption or missing evidence that could
  change the conclusion. Use a target-selected severity rubric when supplied;
  otherwise explain priority through impact and urgency without inventing policy.
- A bounded correction direction or verification need that the authorized owner
  can act on, without implementing it or prescribing a staged refactoring program.

Keep findings short enough to assess and specific enough to reproduce. Consolidate
symptoms of the same cause when that clarifies the correction; retain distinct
impacts where one fix would not cover them. Separate actionable defects from open
questions, speculative concerns and optional style suggestions. Do not manufacture
findings or scores. If scoring is explicitly requested, state the rubric and its
coverage limits; a score does not replace evidence.

Include the reviewed subject/scope, applicable authority, common method used,
specialist coverage absent, checks actually performed and unresolved limitations.
When there are no supported findings, say so for the inspected scope. That does not
mean universal correctness, a passed specialist gate or acceptance of the change.

Keep review read-only. Return prose in the conversation by default. If explicitly
asked to export it, use the caller-selected destination, format and overwrite rules;
that write does not authorize code repairs, tracker mutation or publication. This
operation does not provision a framework report store or a machine report schema.
If independent acceptance is required, preserve the target's subject and reviewer
requirements and identify self-review honestly. Recommend the next authorized owner
for repairs or missing verification; do not grant that authorization yourself.
