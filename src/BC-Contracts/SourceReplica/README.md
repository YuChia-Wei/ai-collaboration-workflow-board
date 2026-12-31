# Project source replicas

SourceArchive owns this contract within the ExternalSources supporting subdomain. Its published revisions and operation receipts are independent of the [external PBI observations](../Planning/README.md) managed by SourceObservation. The service and schema identifiers remain unchanged.

The .NET Board serves `workflow-board/source-replica/1`, schema version `1.0`, through YARP. Submit commands to `POST /api/local/source-replica/commands` and queries to `POST /api/local/source-replica/queries`. Open the product’s **來源副本** (source replicas) tab to upload a local folder, read a published revision and download its verified files. SQLite logical snapshots and selected Git revisions retain their external write authority. The Board stores the selected immutable metadata and bytes for a registered product. Source tasks and native collaboration tasks have independent identities.

The [SQLite round-trip tests](../../Tests/ExternalSources/SourceArchive.Tests/ReplicaRoundTripTests.cs) exercise the commands, queries, operation receipts, activation races and revision isolation. [Client integrity tests](../../Tests/ExternalSources/Web/source-replica-client.test.mjs) check revision, manifest and receipt validation. [YARP browser acceptance](../../Tests/Acceptance/SourceArchive/browser.mjs) covers upload recovery, verified downloads, Markdown and JSON reading, scoped bearer permissions, and read-back through the CLI and MCP.

## Identity and operations

Each envelope carries its profile, schema, project_ref, command or query, and payload. Commands add operation_id and expected_revision. The project reference identifies the selected store, personal namespace and registered product. The service derives the owner and capabilities. Reads require read; changes also require plan. Retain the exact request until the operation result is confirmed. [Schema](schema.json) · [Request examples](examples.json)

## Commands

Each command payload includes `source_id`, `workflow_id`, `source_revision`, all
stable opaque identifiers (1–160 ASCII ID characters). A source revision may be
a Git commit or SQLite logical snapshot ID; Git is not mandatory.

- `replica.begin`: also `manifest_hash`, `manifest`.
- `replica.chunk.put`: also `chunks`, an array of `{path,index,content_base64,
  chunk_hash}`. The batch is atomic, including its single receipt.
- `replica.activate`: also `manifest_hash`.

A manifest contains `source` object, `workflow` object with `id`, `title`, `status`,
and `files` array. Each file requires `path`, six-octal-digit `mode`, `size` (raw
byte count), `sha256`. Additional fields inside the manifest, source, workflow,
and file records are preserved. Workflow ID must equal the payload workflow ID.
Paths use relative `/` segments; absolute paths, backslashes, colon, control
characters, empty/dot/parent segments and exact duplicate paths are rejected.
Uploaded paths are never written to a filesystem. Modes are preserved as data;
symlinks are not followed. Raw binary uses canonical padded base64.

Hashes have prefix `sha256:` and 64 lowercase hex digits. Chunk hashes cover raw
bytes, not base64 text. File hashes cover concatenated raw chunks in index order.
Manifest hash covers UTF-8 canonical JSON: keys sorted by UTF-16 order, JSON
escaping, no Unicode normalization, safe integer numbers only, no negative zero.
This is the repository's `canonicalJson` / `valueDigest` convention. Unknown
fields remain included in the hash. Original blob bytes must be read without
checkout newline conversion.

Expected revision is the Board head revision for `(owner,store,project,source,
workflow)`; initial value is 0. Begin and chunk commands preserve it; activation
increments it. Operation keys are `(owner,store,project,operation_id)` across
all source-replica command types. Principal-bound digest replay happens before
CAS. Same ID with changed scope/payload conflicts. Rejected CAS receipts are
persistent. Invalid manifests, missing chunks and corrupt content cannot publish.
A version's manifest and chunks are immutable; a conflicting content write fails.
Activation validates every complete file before a transactional CAS updates the
head and stores the receipt. Failed or interrupted staging leaves the previous
published version visible. Earlier published revisions remain readable.

## Queries

All queries include the envelope `project_ref`:

| Operation | Payload | Result |
| --- | --- | --- |
| `replica.capabilities` | `{}` | Project, available operations, exact limits |
| `replica.list` | `{limit,cursor:null}` | Current published workflow summaries, opaque owner/project-bound cursor |
| `replica.read` | Source/workflow/revision IDs | Complete metadata excluding files, manifest hash/count/bytes and Board revision |
| `replica.board` | Same IDs, `offset`, `limit` (1–50) | Fixed-version task cards, total/has_more, projection diagnostics |
| `replica.manifest` | Same IDs, `offset`, `limit` | Fixed-version file records, total, offset, has_more |
| `replica.file.chunk` | Same IDs, `path`, `index` | Raw-base64 chunk and raw-byte hash |
| `replica.chunks.read` | Same IDs, `refs:[{path,index}]`, `max_response_bytes` | Bounded chunks, `has_more`, remaining refs |
| `replica.operation.get` | `{operation_id}` | accepted / rejected / unknown and original receipt when known |

Read responses include the exact project/source/workflow/source revision. Reads
of staging versions are unavailable. A manifest page plus the metadata from
`replica.read` reconstructs the original manifest and hash. Empty files have zero
chunks; their SHA-256 still verifies. Batch read callers must follow `remaining`
until empty, verify each chunk hash and reconstructed file size/hash, then verify
manifest hash/count. A cursor from a different owner, project, store or page size
is refused; there is no global project/source fallback.

### Reading task results

Both implementations run [the same task examples](task-projection.json).
The board checks `result_summary`, scalar `result` and `outcome` on the task
and its metadata first. It then looks for a nonblank `result.summary` string
in those two places. Other result fields remain in the original file.

Only the historical file reader accepts a repeated JSON property with an
equal value. A conflicting value anywhere in the file excludes that whole
file from the task view and produces `malformed_json`. Other files still
contribute cards. The immutable bytes, their hashes and the strict rules
for commands and manifests remain unchanged.

## Bounds and operational limits

| Bound | Value |
| --- | ---: |
| Request UTF-8 canonical JSON | 300000 bytes |
| Manifest canonical UTF-8 JSON | 240000 bytes |
| Raw chunk | 49152 bytes; final chunk is exact remainder |
| Chunk write batch / read references | 32 maximum |
| File | 16777216 raw bytes |
| Workflow version | 33554432 raw bytes |
| Files per version | 1000 |
| List / manifest page | 50 maximum |
| Batch read response budget | caller specifies 70000–300000 bytes |

The request bound still applies to batches: four full chunks fit, while up to 32
small chunks can share a request. Listing also caps response content and may
return fewer than requested. Pagination does not omit remaining rows. Manifest bytes bound header and manifest reads. Staged data and published revisions retain their original bytes.

## Reading task cards

Task cards are a projection of verified files at one immutable revision. Open tasks, results, source documents, verified downloads and metadata by the saved project, workflow and source revision. Select another saved revision explicitly.


`source-board/1` recognizes task JSON/YAML (including nested `metadata`), explicit
`tasks` arrays/maps in workflow files or manifest metadata, workflow `steps`, and
Markdown YAML frontmatter. Canonical `tasks/` definitions take precedence over
inline summaries. The original status is retained: `done`, `deferred`, unknown
values and missing status are not converted to native lifecycle transitions.
Each card carries `source_path`, `source_selector` and `identity_basis`.

The query is paginated by task offset, with at most 50 cards and 260000 canonical
JSON bytes per response. Follow `has_more` using `offset + tasks.length`; a page
may contain fewer than the requested limit. Every page is bound to the same
project/source/workflow/revision/manifest hash and `projection_version`.

Parsing is bounded to regular UTF-8 JSON/YAML/Markdown files of at most 1 MiB,
5000 distinct tasks, 4000 characters per display field and 50 dependencies
(200 characters each). Long display fields set `details_truncated`; originals
remain available. Unsupported, malformed, oversized or conflicting definitions
set `projection_complete: false` and `issue_count` with at most the first 50
diagnostics (32 KiB combined, so a diagnostic-heavy page still fits a task);
the UI must show that partial result rather than imply an empty/complete board.
`complete: true` still describes replica byte integrity, independently of parsing.
YAML uses the core schema with bounded aliases; links are never followed.

The service checks the route kind, profile, and schema before dispatching. Clients check the returned project, source, workflow, revision, offset, chunk references, sizes and hashes. Activation verifies every complete file before publishing the new head and receipt atomically. Wrong, missing or duplicate chunks prevent publication.
