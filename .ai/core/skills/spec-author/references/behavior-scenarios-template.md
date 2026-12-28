# Default Behavior Scenarios outline

Portable prose guidance for `draft` or `normalize`, used directly for standalone
histories or embedded in a System Specification/product behavior manual. Honor
the target's selected format, IDs, authority and destination. Include only useful
sections; this outline requires no knowledge package, schema, runtime or tool.

```markdown
# <Business flow / Behavior Scenarios>

## Scope, sources and authority

- Subject, exclusions, audience and maintainer:
- Scenario ID/version and acceptance status: <exploratory / proposed / accepted with decision reference / unresolved or conflicted>
- Evidence basis: <not inspected / inferred-from-code / observed at runtime; fixed revision and method>
- Source requirements/contracts/accepted examples: <IDs, revisions, sections, status>
- Rule and scenario decision owners; authorized editors:
- Object identities and data meanings: <quantities/units, documents, state meanings>
- General System Specification / human reading entry: <existing links or explicit gaps>

## Flow index, when useful

| Business flow | Contract references | Scenario IDs / links | Test-design IDs / links | Evidence status / references | Maintainer | Open questions / decision owner |
| --- | --- | --- | --- | --- | --- | --- |
| <flow> | <existing docs or missing> | <existing IDs or missing> | <existing design or not designed> | <not run / code inference / runtime result, revision> | <owner or unknown> | <question or none known> |

<This optional reading index can be the whole requested manual entry. Link
existing artifacts in place; no duplicate prose, knowledge package or other skill
is required to build it. Missing values are valid and visible.>

## Step map and version baseline, when useful

| Step ID | Trigger / entry | Processing unit | Before / after state references | Async boundary / completion | External calls |
| --- | --- | --- | --- | --- | --- |
| <shared ID> | <actor, event or batch / route> | <known component or unknown> | <scenario step / record IDs> | <sourced signal or unknown> | <boundary and contract or none known> |

- Repo/service/batch baselines: <each repository and fixed revision/artifact, affected step IDs; unknown stays unknown>
- Representation authority: <target-selected truth; by default this table governs its own derived diagrams, not independent target sources>

<Reuse IDs in diagrams, notes, designs and findings. On revision drift, identify
impacted steps/guarantees and mark their conclusions pending recheck; keep old
results on the old baseline. Resolve source conflicts with the target owner.>

## Cross-step guarantees, when useful

| Guarantee ID / condition | Guarantee location / level | Covered entries, paths and revisions | Downstream assumption | Owner acceptance / decision source | Evidence basis / enforcement coverage | Invalidation / recheck condition |
| --- | --- | --- | --- | --- | --- | --- |
| <ID / excluded trigger> | <step, business/backend, front end or process> | <actual scope or unknown> | <bounded claim or unresolved> | <existing acceptance axis> | <existing evidence axis and coverage, not policy alone> | <bypass, drift, missing sync or changed guard> |

<Bounded static exclusion needs an owner-accepted guarantee and fixed-revision
path:line evidence for every covered entry: guards dominate effects and their
conditions exclude the trigger. Label the conclusion static; observed execution
is separate. Policy alone, frontend-only controls, an unaccepted inference or
uncovered entry leaves risk. Scope exclusion stays distinct from impossibility.>

## <Scenario ID>: <representative normal or rejection history>

- Basis and purpose: <sourced expectation and/or recovered current behavior; no inference of a universal rule>
- Starting state and retained documents:
- Completion/observation points: <acceptance, waiting, confirmed completion as sourced>

| Step ID / source IDs | Same object / before values and documents | Action, command or event / inputs | Expected after values, effects and preserved documents | Next legal/rejected action and guard | Owner acceptance status |
| --- | --- | --- | --- | --- | --- |
| <ID> | <identity and quantities> | <trigger and amount> | <independently derived; distinguish pending from completed> | <condition/source> | <status> |

<Include relevant sourced normal/rejection branches. Rejection records unchanged
values/documents and prohibited new effects only where specified. Unknown audit,
retry, ordering, timeout or side effects remain unknown; do not invent them.
A display label does not replace the quantities or guards deciding the next action.>

## Multiple records of the same fact, when relevant

| Step ID / fact | Record ID / value and meaning | Authority at this point / source | Writer / synchronization owner and completion | Next reader / assumption | Unknowns |
| --- | --- | --- | --- | --- | --- |
| <ID / amount or enabled status> | <one row per replica, including placeholder/zero/missing> | <which record governs this operation, or unresolved> | <responsibility, sync point or missing update> | <reader step / condition> | <gap, not inferred consistency> |

<Use the expected and current-behavior records independently. Link a supplied
writer/reader test design by artifact, method and case/step IDs when available;
this optional reference does not require another skill/package to author history.>

## Observed or statically inferred history, when recovering current behavior

| Step ID | Evidence basis / method | Fixed source revision / location | Before values and documents | Action / event | Observed or inferred after values, effects, documents and next-action guards | Limits / related expected step |
| --- | --- | --- | --- | --- | --- | --- |
| <ID> | <inferred-from-code: inspected symbols; or observed: command/operation, environment, log> | <commit/artifact and exact source/evidence link> | <evidence-supported state> | <trigger> | <current behavior only, not approved intent> | <unobserved paths, uncertainty, conflict or missing expectation> |

<`accepted` is owner acceptance of a claim with a decision source. `observed` is
a result actually seen at runtime; fixed-code reading is `inferred-from-code`.
Record them independently, even when they coexist or conflict. Without independent
behavior authority, leave the expected table and legal-next-action claims
unresolved; do not copy implementation output into them. Missing runtime evidence
means not observed, not failure. Request acceptance / confirmed completion above
are lifecycle points and do not imply approval of this specification.>

## Discovery and unresolved decisions

| Case / claim ID | Source and status | Missing policy or conflicting claim | Impact | Designated decision owner / evidence needed | Disposition, optional | Recheck point, optional |
| --- | --- | --- | --- | --- | --- | --- |
| <ID> | <basis> | <question> | <affected steps> | <owner or unresolved> | <pending / correcting / protected elsewhere / non-defect with justification / fixed at version with evidence> | <entry, guarantee or repo revision change; case/step IDs and needed evidence> |

<An accepted example may establish this case if target authority permits.
It does not establish all cases; preserve conflicts pending the designated owner.
Protected elsewhere is bounded protection, not always safe; record its guarantee
and uncovered paths. Fixed at version requires actual evidence. New revisions
receive their own recheck results; old conclusions retain their original version.>

## Verification links and change impact

- Related test-design IDs or missing verification decisions:
- Actual implementation/test/evidence references and revision, or not implemented/not run:
- Affected rules, steps, designs and evidence when expectations change:
```

Engineering verification adds risk, boundary, data, method, independent oracle
and observations under `test-designer`; this outline describes product behavior.
Implementation and actual results retain separate identities and statuses.
