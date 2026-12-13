# Collaboration topics for selected tasks

Use only the sections identified by the initialization method. Reuse existing
project rules and destinations. Adapt missing clauses to the project's chosen
language and verified paths. Omit these authoring notes and unselected topics.

## Delegation and cost

Delegate only within the task's authority and available runtime. Delegate
when required or when the work benefits from it. State the task, allowed
reads and writes, expected result, evidence, stop conditions and integration
owner. Keep one tracked writer per worktree. Authors cannot independently
review their own changes.

Use deterministic tools for mechanical work. Follow the adopted model policy
and any authorized user choice. Select the least costly sufficient model and
supported effort for the task. Specify both explicitly without inheriting
the parent model. Stop the affected delegation if the policy or selection
is missing, unavailable or conflicts with runtime overrides.

Reuse approved choices. A role or available model grants no spending authority.
Explain any proposed escalation and get explicit authorization for a visible
separate task before increasing cost or effort or changing provider. Report
actual invocation identity and any uncertainty separately from configuration
and cost. Keep personal settings out of shared policy.

Keep team model preferences and custom agent instructions project-owned,
separate from managed resources. Preserve local choices and unknown entries
during updates. Compare baseline, local and candidate values before adopting
a changed default.

## Registered roles

Only for a project using role management, resolve the task through its
chosen registry and explicit route. Verify the selected package and its
runtime entry before delegation. Overlap is a reason to compare roles,
never to switch routes silently. Registration proves neither installer
ownership nor runtime activation.

For this framework's project layout, custom packages belong in
`.ai/project/sub-agents/` and provenance and routes in
`.ai/project/sub-agent-registry.json`. Use the project's verified paths
for other layouts.

## Public requirements and pull requests

Public Epics, Features, User Stories and tickets must explain the problem,
beneficiary or outcome, scope, relevant scenarios, observable acceptance and
real dependencies without private context. For PRs give the problem, resulting
behavior, scope, related requirements, validation, review findings and limits.
Apply this boundary to descriptions, comments, reviews and filled templates.

Keep execution authority and its approval or revision history, agent assignments,
handoffs, integration or resume instructions and checkpoints out of these
channels. Use the selected work record for those. If unavailable, report the
gap privately. Never substitute a ticket, PR, comment or another store,
or claim a handoff occurred.

Classify by purpose. Product permission behavior, inventories, decisions,
design discussion, requirement revisions, linked dependencies, evidence
and concise completed, pending or deferred scope belong in product discussion.
For example, explain who may approve a refund. Keep permission to push a
change private. Link relevant results with coverage limits and omit raw logs.

Check content before writing. Correct violations within the authorized scope.
In read-only review report the issue and a bounded correction without editing.
Preserve IDs, decisions, uncertainty, acceptance meaning and unrelated history.
Preserve the team's format and provider. Neither a draft nor its review
grants execution permission or proves implementation, adoption or acceptance.

## Work records and handoff

Use the team's chosen workflow mechanism to record and retrieve execution
authorization, revisions, assignments, handoffs and checkpoints. Keep access
within the authorized audience. Preserve prior decisions and results with
their scope, open questions and evidence. Use the agreed format and lifecycle.

If a required record or transfer is unavailable, report what is missing and
which work depends on it. Do not publish the material in an Issue or PR, choose
a fallback store or claim a transfer. A handoff alone grants no new permission.
Do not require a particular provider, format, deployment or separate service.

## Engineering policy

Follow the team's actual Git and tool decisions, including opt-outs. If the
project adopts `engineering-policy`, inspect its named decision and verify
the selected installation. Check the full proposed commit message and each
committed tree with the adopted operations. Confirm repository, solution,
operation support and current permissions again on a host or worktree change.
If a required operation is unavailable, block only dependent work.

## Framework selection

When this framework is present, identify the actual selection and project
configuration, their purpose and when to read each. Check the target's
layout, including supported legacy locations. In the current project layout
these are `.ai/project/installation.json` and `.ai/project/framework.json`
when present. Only link verified paths appropriate for the reader.

- **Selected.** Inspect the effective `skills`, `adapters`, `knowledge`,
  `bindings` and any selected `sub_agents`. A preset or `expanded_from`
  describes a starting point. The stock `knowledge` preset selects ADR and
  Lesson skills. Both it and `complete` currently have empty knowledge lists.
  A customized selection may differ. Never infer contents from either name.
- **Installed.** Verify the actual installation lock, managed resources and
  runtime entries. Missing, conflicting or stale evidence leaves availability
  unconfirmed. A skill being available does not prove it ran.
- **Adopted.** Use the project's decisions, applicable bindings and exceptions.
  Keep machine preferences separate. Initialization consumes no specialist
  knowledge and changes no configuration, bindings or policy decisions.

For a task claiming package coverage, verify the package, version and resource
against the actual installation. Follow the consuming operation's access
rules. A readable example or navigation guide does not establish adoption.
Check applicable bindings, selectors, authority and exceptions before treating
a package rule as required. Preserve independent project rules and opt-outs.
If evidence is missing or conflicting, state the gap and stop only work that
requires the unverified coverage.
