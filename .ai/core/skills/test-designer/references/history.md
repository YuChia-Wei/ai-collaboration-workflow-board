# Designing a stateful test

Choose histories where shared data, order or partial failure changes the
result. Bind operations, assertions and excluded claims to the accepted
contract. Derive expectations independently of the implementation and
captured output.

| Claim | Minimal design | Limitation |
| --- | --- | --- |
| Guard or transition from a known state | Set up that state and exercise the next real operation. | Injected state cannot prove how an earlier operation produced it. |
| Effects of preceding operations | Use one identity, execute the relevant steps and check intermediate and final values, effects and preserved records after rejection. | Controlled ports do not prove real adapters or UI. |

An object or component can establish a local transition. Include application,
persistence or publication boundaries only for claims about those interactions.
See [fixture or history](examples.md#fixture-or-history) for two designs.

## Writer and reader across records

- For a relevant writer step, identify which fields it changes in which
  records. Include temporary zero or disabled values, stale items and missing
  data where they affect the next reader.
- Pair those values with the reader's assumptions, their authority and the
  required synchronization point. Focus on pairs that could break an
  assumption. A common status label cannot establish agreement. Leave missing
  synchronization policy or expected values unresolved.
- If the interaction matters, exercise the writer then reader. Check old and
  new identities, relevant authoritative records, intermediate replicas and
  outbound requests. An upstream guarantee excludes a path only at the
  supported entry and revision. Check alternate batch entries separately
  from UI-only restrictions.

Keep shared record, guarantee, rule, scenario and step IDs in the caller's
chosen design. Include method and case IDs so a specification can reference
the design independently. At implementation map them to actual test IDs,
calls and assertions. Revisit affected pairs when revisions change. Preserve
prior outcomes and distinguish design from execution.

## Asynchronous effects

Separate request acceptance, waiting and confirmed completion. Source each
observation, completion signal, permitted next action and bounded wait.
A timeout may leave the outcome unknown. Never infer a completed change from
acceptance or substitute a mock for a required real interaction.
