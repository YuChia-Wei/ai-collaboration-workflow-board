# GWT Test Implementation Review

Use with the test route, its fresh effective `TEST-GWT-001` / `TEST-BDDFY-001`
rules, the canonical [test standard](test-standards.md)
and the [handoff contract](../../engineering-common/references/GWT-TEST-HANDOFF-CONTRACT.md).

Start with the accepted example or contract (standard section 3.1).
If dispatch must reserve two boxes for seven items, an integer-division
test alone misses the warehouse decision. A business example needs named
GWT calls or the equivalent fluent steps, even for a short calculation
or a contract refusal. Preserve explicitly required scenarios. For a
purely technical property without a step obligation, accept a focused
Arrange-Act-Assert test. Check its real operation and independent assertions
without demanding step wrappers. Flag missing source evidence separately.

For GWT, follow the selected scenario/data row through the test entry point and actual
step bodies. Check that material Given values remain visible, When invokes the
real subject with the designed inputs, asynchronous work completes, and every
Then maps to an assertion of that operation's observable outcome. Judge this
under `TEST-GWT-001` regardless of runner. For Use Case and integration
scenarios, check the BDDfy default or explicit opt-out separately under
`TEST-BDDFY-001` using the target's decision and configuration.

Use these defect probes only when their conditions apply:

| Suspicious implementation | Evidence needed before a finding |
| --- | --- |
| Comments above `Assert.Equal(2, boxes)` | On a business scenario with only inline code the count can be correct and the required step calls still missing. Report the form defect separately. |
| `ThenBoxesRequired` checks only `boxes >= 0` | When two boxes are specified, one or three also pass. Report the missing exact outcome even if the scenario reads well. |
| `Given...` contains the expected-result assertion | The assertion is scenario verification rather than a fixture validity guard, and the designed When/Then responsibility is lost. |
| Empty/fabricated `When...` and a default result | The real subject never executes; a zero/false/null assertion can pass on initialization alone. |
| `Then...` calls the command/query again | The assertion observes another invocation rather than the captured When result; distinguish permitted read-only observation from repeating the trigger. |
| Assertions only check non-null/success | A required amount, state, exception detail or interaction outcome is missing. |
| A fixture claims a lifecycle state | The setup never reaches it, or another invalid input can cause the observed failure. |
| A rejection test checks only the error | Required state or pending events can change undetected. Check for a live collection mistaken for a snapshot or an empty fixture that hides a clear. |
| Any pending event satisfies Given | A creation event can hide a missing deletion event. If the example promises to preserve a specific event, verify its type and subject before the action and compare the full snapshot afterwards. |
| Expected value is recalculated with the subject algorithm | The expected outcome lacks an independent source and can repeat the same defect. |
| Async step is unawaited or blocks | The selected runner does not await completion, or `.Wait()` / `.Result` creates blocking behavior. Do not infer runner behavior from a Task-returning name. |
| Several theory rows share one identifier | Results cannot be mapped to the selected source cases; shared parameterization itself is valid. |
| A report says all scenarios passed | Actual results are absent, filtered, skipped, zero-discovery or belong to other code/profile inputs. |

Report actionable source-backed findings with the affected test/step and missing
outcome. Do not demand a specific helper spelling, one assertion per English
sentence, or separate test methods for equivalent parameterized rows. The
permitted compact technical form still checks the specified exception or
failure result and any required state and events. Runtime passes and
structural checks support review but cannot establish scenario fidelity.
