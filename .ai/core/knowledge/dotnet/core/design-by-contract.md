# Design By Contract Semantics

Rule ID: `CONTRACT-SEMANTICS-001`.

This standard preserves Design by Contract semantics without requiring a
particular API, package, or shared base class.

Apply this rule where the target adopted Design by Contract or supplied an
explicit precondition, postcondition or invariant. Use the accepted contract
API and failure form, including target-owned exception or result types. Confirm
that failed construction or transitions expose no usable invalid state.

## Contract Categories

- A precondition rejects invalid input or an invalid state before behavior runs.
- A postcondition verifies the observable state/result promised by a successful
  operation.
- An invariant must hold for every externally observable valid Aggregate or
  Entity state.

Commands enforce their own preconditions on every entry path. A caller may use
`Can*`/`Is*`/`Has*` for feedback, but that answer is not authorization to skip the
command's checks. Reuse the same domain predicate rather than maintaining a
different caller-side rule. A command valid from every state needs an explicit
business justification, not an arbitrary guard merely to look validated.

Validate all inputs, required loaded state, child-local rules and aggregate-wide
conditions before committing mutation. A rejected command preserves all root
and child state and the entire pending-event collection. Checking after changing
one child is insufficient when a later child can reject. Prepare and validate a
candidate change, or use another verified atomic mechanism when checks cannot
all precede mutation. A postcondition exception does not roll back state/events;
do not catch it and continue saving a partially changed aggregate.

## Implementation Boundary

A target may implement these semantics with:

- standard guard clauses and exceptions;
- a target-owned assertion/contract helper;
- an explicitly selected third-party package;
- focused tests where runtime postcondition checks are intentionally omitted.

The selected mechanism is target-owned technology/architecture evidence. This
framework does not prescribe a `Contract` package, `Old(...)` API, exception
type, or production enable/disable switch.

## Required Behavior

1. Preconditions execute before state mutation.
2. A rejected operation leaves modeled root/child state and pending events unchanged.
3. Postconditions execute only after the operation has produced its candidate
   result/state.
4. Event-sourced postconditions may inspect the last pending event but must not
   mutate state outside `When`.
5. Invariants contain Domain truth and no persistence, broker, clock, or other
   Infrastructure I/O.
6. Tests assert both rejection and preservation of state/events.

## Illustrative Shape

```csharp
public void Rename(ProductName newName, DateTimeOffset occurredOn)
{
    ArgumentNullException.ThrowIfNull(newName); // precondition

    Apply(new ProductRenamed(Id, newName, occurredOn));

    // Optional runtime postcondition helper; the semantic check is required,
    // but this helper name is not canonical framework API.
    Ensure(Name == newName, "The applied event must update the name.");
}
```

Targets that do not perform runtime postcondition checks must prove the same
promise with focused Domain tests.
