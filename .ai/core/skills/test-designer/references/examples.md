# Choosing a test that can expose the fault

Use only the example relevant to the risk. The contracts, limits, case IDs
and infrastructure here belong to the examples. Replace them with the
target's accepted sources. These are designs, with no authority to execute
tests, access credentials, change services or touch production data.

## Boundary and replay

Suppose a task accepts at most 32 distinct pending blockers. A bidirectional
link counts once. Start with 31 known links. Add a 32nd, replay it and
present the reverse reference. Expect exactly the same 32 links after each
replay. Reject a distinct 33rd and compare the full set with its pre-attempt
snapshot. While the first task is full, a second task must still accept its
first link. On the first task, resolve one link and retry the rejected one.
Expect exactly the other 31 and the new link. These inputs distinguish an
off-by-one guard, double counting and a global limit. A domain test alone
cannot show atomicity across storage writers.

## State after rejection

When refusal must leave records and pending effects intact, take independent
value snapshots before the real attempt. Start with nonempty history if the
fault could clear it. Use valid unrelated inputs, assert the specified error,
then compare the surviving records, identities and effects with the snapshots.
A live reference may change along with the subject. Checking only the error or
the final count misses a replacement. Observe durable state separately if the
contract covers a committed transaction.

## Form and delayed response

To catch a misbound field, submit the real form with distinguishable values
and read back the expected fields via the API. Hand-built HTTP bypasses the
form. If the target protects the current selection from stale responses, open
A, submit, switch to B at the same revision, then deliver A's delayed success.
Expect A's submitted values on A and B's original values on B and in the form.
An implementation that compares only revisions could show A's values on B.
In a separate case return 503. Check for no false success and read both records
back against the failure contract. B must receive no write. A 503 alone does
not prove that A was unchanged.

## Fixture or history

For a guard on available quantity, a single supplied state can expose a wrong
comparison. To detect a cancellation that fails to release a reservation,
reserve, cancel and request again on the same identity. Check intermediate
and final quantities from the accepted arithmetic. Injecting the expected
post-cancellation state skips the very failure under test.

## Isolated recovery

FT-X05 asks whether a restored copy works independently. Limit the design
to an explicitly authorized disposable sandbox with two physical databases.
Restore known records to the second database while the source is online.
After the authorized removal of the stopped disposable source, verify the
records against their original values. On the same reachable replacement,
expect explicit rejection of the old credentials and a successful write and
read-back with the new ones. An offline source cannot prove credential
rejection. A new write alone could pass on an empty database. This case
says nothing about atomic first publication.

## Concurrent first publication

FT-X06 covers two writers racing to publish the same initial identity.
Use distinct complete payloads and synchronize both attempts before either
publishes on shared storage. Observe a real reader during and after the race.
Expect absence or one whole payload during publication and the agreed winner
afterward. Check both writer outcomes against the conflict rule. Sequential
retries, separate stores or a final count alone can miss a mixed version.

## Interrupted first publication

FT-X07 interrupts the writer after staging starts but before publication
completes. Observe the shared store through the reader after interruption
and, if specified, on retry. Check that no partial version becomes visible
and that any retry follows the recovery contract. A clean concurrent run
never exercises the interruption.
Neither first-publication case demonstrates restoration to another database.
