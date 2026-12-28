# Default entity specification template

Optional prose outline for an entity, aggregate or value object. The target
chooses its modeling conventions and file format. Do not create an aggregate or
persistence decision merely to populate this outline.

```markdown
# <Entity / value object>

## Context and sources

- Type: entity
- Model kind: <accepted entity/aggregate/value object or unresolved>
- Status/version:
- Accepted owner/context and scope:
- Source requirements/decisions: <IDs, references, revisions/sections and status>

## Identity and structure

- Identity/equality semantics: <accepted semantics or open>
- Relationships and ownership: <distinguish references from ownership>

| Attribute | Meaning and accepted type | Constraints/defaults | Source/status |
| --- | --- | --- | --- |
| <name> | <meaning> | <supported constraint or unresolved> | <reference> |

## Invariants

| Rule ID | Invariant | Applies during | Invalid-state outcome | Source/status |
| --- | --- | --- | --- | --- |
| <ID> | <rule> | <lifecycle scope> | <observable rejection/effect> | <reference> |

## Lifecycle and operations

| Operation/transition | Inputs and preconditions | Postconditions/state/effects | Rejection conditions | Source |
| --- | --- | --- | --- | --- |
| <accepted operation> | <contract> | <contract> | <contract> | <reference> |

## Linked behavior examples, when useful

<Reference or inline stable scenario/step IDs with the same entity identity,
before/after values, operation guards, preserved records and rejection effects.
Link each decision to an invariant/rule and its status; distinguish a display
label from the data deciding the next operation. See the authoring method's
cross-operation guidance. Keep observations and execution evidence separate.>

## Relevant boundary constraints

<Only supported immutability, concurrency, persistence or serialization
constraints. Leave unspecified choices open.>

## Observable acceptance and existing references

<Invariant and transition criteria, edge cases, expected observations and
source links; distinguish plans from execution. Link existing test-design/evidence
IDs and actual status when available.>

## Assumptions, conflicts and open decisions

<Claim, basis, impact and decision owner/evidence needed.>

## Source bindings and coverage limits

<Claim/ID to reference/revision/section, evidence kind, authority status and
missing knowledge.>
```
