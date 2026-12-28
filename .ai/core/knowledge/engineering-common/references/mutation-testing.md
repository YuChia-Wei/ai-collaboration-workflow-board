# Can this test distinguish a specific fault?

Use a small mutation experiment when a plausible regression could pass the
current tests, a defect escaped, or the target requires evidence. Start with
one consequential decision. Skip routine mutation runs when the existing
evidence answers the question. Keep required scenarios and real interactions.

## Before changing anything

Name the accepted rule, the real operation, one wrong implementation and the
observation that should differ. Derive the expected value independently.
Choose the smallest repeatable boundary that reaches the decision. A design
can predict the failing assertion. A reviewer can challenge the prediction
without editing the subject. Neither activity establishes an executed result.

## Example — a refusal must preserve prior receipts

Two entry points share a product and each keeps its own successful rename
receipts. A stale rename must leave both histories and the product unchanged.
Consider clearing the rejecting entry's receipts just before rethrowing the
stale revision error. An empty history remains empty, so testing only a fresh
loser can miss the fault even when the test checks the exception and count.

| Operation on the same product | Product after operation | Registry receipts | Task receipts |
| --- | --- | --- | --- |
| Register Alpha | Alpha, 1 | empty | empty |
| Registry renames at 1 | Beta, 2 | Beta, 2 | empty |
| Task entry renames at 2 | Gamma, 3 | Beta, 2 | Gamma, 3 |
| Registry tries another name at 2 | rejected, both read Gamma, 3 | Beta, 2 | Gamma, 3 |

Use the same product ID throughout. Check the rejection and the exact records
including identity, name and revision. Losing Beta's receipt should fail the
last row. This in-memory sequence makes no claim about persistence or races.

## Bounded execution

When implementation and execution are authorized, use an isolated copy of
the selected revision or a target-approved tool. Keep the tests, inputs and
environment fixed within each pair. Verify test discovery and a passing clean
baseline. Change only the chosen decision and rebuild the affected subject.

1. Compare the original tests on clean and altered subjects. Trace any failure
   to its assertion. Preserve a survivor even if the overall score looks good.
2. If protection is missing, strengthen only the relevant test. On the clean
   subject it must pass. On the same mutant it should fail for the predicted
   reason. An already effective test needs no duplicate.
3. Even on interruption, remove only the experimental change or discard the
   isolated copy. Verify original product bytes, rerun the clean cases and
   inspect the delivery diff. Never change product behavior to raise a score.

Keep the case, rule, source, replacement, actual runs and failure reason in
the normal result. Distinguish a retrospective experiment from test-first work.
An absent tool, broken baseline, stale build, zero discovered cases or unrelated
failure cannot demonstrate detection. Report the affected claim as unresolved.

## Investigate survivors

| Question | Response |
| --- | --- |
| Did a selected case reach the decision? | Check discovery and coverage. Add a missing input or history only when sourced. |
| Did that input make the outcomes differ? | Try equality at a cutoff or a nonempty prior state. |
| Was the difference observable but unchecked? | Assert the contractual value or effect, including what must be preserved. |
| Did the expected result change with the implementation? | Replace the shared calculation with an independent example or rule. |
| Are the alternatives identical over the supported domain? | Explain the domain and proof. For integers, `n < 33` and `n <= 32` agree. Passing examples alone cannot establish equivalence. |
| Is the required outcome unknown? | Return the distinguishing input and alternatives to the rule owner. Keep the decision open. |

Preserve raw tool outcomes separately from this interpretation. Do not expand
the input contract, weaken checks or silently exclude a survivor to meet a target.
