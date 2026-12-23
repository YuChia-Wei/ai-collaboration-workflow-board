# Read selected installed knowledge

Use this procedure only for requested or target-required knowledge coverage.
Keep the capability and operation from the calling method. Work within its
permissions. Design and review gain no implementation or execution rights.

## Verify the installation

1. Obtain the caller's canonical `project_root`, externally observed raw
   `expected_lock_sha256` of `.ai/framework.lock`, installed selection and
   lock, execution mode, affected paths and file types, technology, requested
   coverage and permitted authority inputs. Never select technology by suffix.
2. Choose a candidate package and resource ID from the requested task and
   the operation's `knowledge_consumption` allowlist. For each independent
   read, take `authorities` from all bindings for that package and resource
   in the pinned selection, before applying semantic selectors. Supply the
   exact permitted `{path, sha256, selector}` rows once per (path, selector),
   or `[]` if none are required. Reject duplicate inputs and conflicting or
   mismatched hashes. Missing permission blocks that read.
3. Use the read-only
   `distribution.catalog.read_installed_resources(project_root, expected_lock_sha256, authorities, resource=(package, resource_id))`
   through the verified engine-2 source closure in an isolated `-I -B` host,
   or follow the same installed-file reader protocol. Do not introduce a second
   parser, import from an ambient checkout or change configuration.

For a full index, omit `resource` and supply authorities for every saved
binding. A scoped result covers only that resource and its saved bindings.
The reader checks lock-2 identity, all managed members, persistent project
inputs, maintenance markers and the required raw authorities. Missing or legacy locks,
unsafe paths, drift, undeclared authorities, `InstallationError` or
`DistributionError` leave no usable partial index. Never substitute source
files or a different skill's resources.

A successful index contains `lock_sha256`, `candidate_identity`, `desired_sha256`,
`resources`, `bindings`, `authorities` and `semantic_applicability: target-owned`.
The bindings are the saved rows. Authority status `raw-hash-matched` verifies
bytes only.

## Select only what this operation needs

Intersect this task and [the skill's metadata](../skill-package.yaml)
`knowledge_consumption` with the verified resource rows. Match the exact
package version and resource ID. Check the row's `resource` for its kind,
rule IDs, allowed capabilities and operations, and any non-null technology
profile.

Except for navigation below, require a saved binding for this resource,
capability and operation. Match its execution mode, path prefix, file type,
technology profile and authorities. A binding for `design` alone cannot supply
`review` coverage. A directory or link grants no access.

**Implementation navigation only.** For `implement` with capability
`local-change` or `implementation`, selected `skill-guidance` and the
non-normative resources it names may guide navigation without a saved binding.
Named resources must have empty `rule_ids` and cannot be `normative-rule` or
`rule-catalog`. Apply the same allowlist, operation, task and any saved binding
constraints to each. This exception does not apply to design or review.

Choose the installed path by the resource's own kind.

| Kind | Where to read |
| --- | --- |
| `skill-guidance` | The managed copy under this skill at `references/knowledge/<package>/<resource.path>`. Only the relative `resource.path` belongs after the package ID. |
| Any other allowed kind, including a guide named by that copy | The returned `member` verbatim. It already includes `.ai/core/knowledge/<package>/`. These files stay in the knowledge package. |

Use bounded direct reads. Match each returned raw SHA-256 and recheck the
lock, markers and authority hashes around the read. Discard results on drift.
A missing or changed copy cannot supply its coverage.

Knowledge explains and examples illustrate. Normative coverage requires an
adopted binding and the target's existing resolver or gate. Keep conditional
rules conditional. The target owner interprets selectors and predicates.
Unclear, stale or conflicting authority blocks that judgment. Do not request
adoption again for an unchanged saved binding.

## Report coverage

Return a transient result with `status` (available, unavailable or blocked),
`loaded_resources` (package, version, resource_id, member, sha256, use_as),
`applicable_rule_ids`, `conditional_rule_ids`, `authorities` (path, sha256,
selector), `coverage` (capability, operation, technology_profile, status,
missing) and `diagnostics` (code, relative_path_or_null, reason, next_action).
Name missing packages, resources, authorities, rules or predicates. Optional
absence leaves that coverage unavailable. Block dependent work for a required
gap and continue independent common work with its limits disclosed. Persist
only to an authorized destination when requested.
