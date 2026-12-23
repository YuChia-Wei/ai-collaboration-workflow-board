# Selected installed knowledge

For spec-author, use capability `specification` and the actual public operation
(`draft`, `normalize`). The caller operation must be present in the matching metadata
consumption row. Selected BDD formulation and DDD discovery/tactical guidance help express
accepted contracts and models. They do not authorize new aggregate, transaction
or business-policy choices. No BDD index or undeclared source resource is needed.

For requested knowledge coverage, take the caller's explicit canonical
`project_root`, externally observed raw `expected_lock_sha256` for
`.ai/framework.lock`, installed selection/lock, the capability and operation specified above, execution mode, affected paths/file types, technology,
requested coverage and permitted target authority inputs.

Choose a candidate package and resource ID from the task and the operation's
`knowledge_consumption` allowlist. Do not infer technology from a file suffix
or select a package implicitly. For each independent read, take `authorities`
from all bindings for that package and resource in the pinned selection before
applying semantic selectors. Supply the exact permitted `{path, sha256, selector}`
rows once per (path, selector), or `[]` if none are required. Reject duplicate
inputs and conflicting or mismatched hashes. Missing permission blocks that read.
For a full index, omit `resource` and supply authorities for every saved binding.
A scoped result covers only that resource and its saved bindings.

Use the read-only
`distribution.catalog.read_installed_resources(project_root, expected_lock_sha256, authorities, resource=(package, resource_id))`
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
Respect saved binding execution-mode, path-prefix, technology-profile, file-type
and authority constraints. Other coverage requires matching saved bindings. Read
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

## Selected method guidance

After the installed-resource reader succeeds, intersect `skill-guidance` with
this skill's consumption allowlist, matching operations and this task. Read the
needed managed copy at `references/knowledge/<package>/<resource.path>` under
this installed skill's root, using the Resource's package-relative `path`, not
the index's installed `member`. Verify its raw SHA-256 against the index with
the same lock, marker and authority checks around the read. For each needed resource
named by the guidance, check its ID against the operation's allowlist and
repeat the scoped read with that resource's ID, the same lock pin and all
authorities for its own bindings. Verify the returned member and digest.
Do not preload all references or fall back to source.

For selected Problem Frames coverage, use `problem-frames@0.1.0` guidance and
its method/example as a lens on assumptions and interface evidence. Established
target selection and task purpose require no renewed adoption or skill-name
invocation. Optional absence leaves ordinary work available; report requested
method coverage unavailable. Requested formal CBF operations still require their
separately selected tools and original snapshot authorization. Method reading
proves neither adopted target rules nor actual product behaviour.
