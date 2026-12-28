# Optional issue-operation settings

## Read and validate at each operation

Use the [current project selection](orchestrate.md#resolve-issue-operations)
from this `orchestrate` or `resume` operation. Revalidate if it changes.
Installation does not cache this choice. This package adds no settings
writer, discovery process or store.

Before any issue operation, require a valid selection under the complete
[settings schema](../schemas/issue-control-settings.schema.json). Only
`issue_control` is allowed in this namespace. Accept omission, the empty string
or one of the exact objects below. Project routes have 1–4096 characters,
no newlines and no surrounding whitespace. Reject coercion and unknown fields.
If validation failed or is incomplete, report the gap and stop issue operations
before probing any provider.

| Setting | Selected behavior |
| --- | --- |
| Missing `issue_control` or `""` | Fully unspecified. Use available AI-native tools under the target's actual permissions; select no framework skill, provider, MCP, local store or fallback. |
| `{"mode":"experimental","route":"issue-control"}` | Resolve the exact experimental issue-control package and read its actual entry. It is currently unavailable: its implementation is a future separate Feature. Stop affected issue operations; do not substitute another route. |
| `{"mode":"project","route":"<exact skill or MCP entry>"}` | Resolve exactly the target-selected skill entry or MCP contract, read its operations and verify availability. A team Azure DevOps skill may be selected this way. Missing/ambiguous routes stop affected issue operations without fallback. |

The planned experimental package is optional, is not installed by default and
has no implementation in this source distribution. Its intended GitHub
Issues/Projects default and local backlog fallback are future work, not available
provider behavior. The retired standalone local-backlog package is excluded from
the current source distribution. Existing installed copies require separately
supported deselection. Retirement does not claim a replacement or migrate data.

## Route changes and authority

Changing project-owned settings after installation affects the next operation;
no reinstall or package-selection edit is needed just to change this routing.
The saved installation selection remains separate from these operation settings.
Installation never creates or rewrites the project configuration implicitly.

A resumed record retains its original provider and item references. A new route
selection does not reinterpret an existing item ID, copy or migrate records,
select a second writable authority, change state, or close an item. Reconcile a
conflicting current route with the item's original owner before dependent writes.
Continue independent authorized work when issue operations alone are blocked.

Every actual provider operation still requires its target permission and task
authorization. This setting does not grant credentials or execution authority.
Keep requirements/functional discussion in Issues and execution authorization,
agent handoffs and resume checkpoints in the selected workflow mechanism.

## Source metadata compatibility

This package declares `configuration.kind: instruction-settings`, its own namespace,
a precise declared schema `{id, version, path}` and JSON-object defaults. This
kind is limited to instruction-only packages without record roles, templates or
tools. Older loaders reject the new fields instead of treating them as record
store configuration. Existing record configuration semantics remain unchanged.

The source loader checks defaults when exact schema bytes enter package closure;
it does not resolve or execute project settings. Its closed assertion subset is
`type` (object/string), `properties`, `required`, `additionalProperties: false`,
`const`, `anyOf`, `minLength`, `maxLength` and `pattern`, plus string annotations
`$schema`, `$id`, `title` and `description`. Unsupported assertions, references,
missing schema identity/path or nonconforming defaults fail closed. This uses no
external schema resolution or new runtime dependency. A full schema validator may
also validate the declared project namespace; the explicit rules above remain
part of both instruction operations.
