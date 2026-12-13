---
name: code-reviewer
description: Review selected code, a diff or concrete implementation guidance for actionable defects against intended behavior and target-owned rules. Use for artifact-based findings; causal investigation of an observed symptom belongs to diagnosis. Keep review read-only.
---

# Code reviewer

Use the `review` instruction operation in [package metadata](skill-package.yaml).
Read [the common review method](references/review.md), establish the subject and
applicable target authority, then trace behavior and return evidence-backed prose
findings. Review is read-only; a request to review does not authorize repair or
external writes.

Select this route for defects in the identified artifact. Investigating why an
observed failure occurs belongs to diagnosis; architecture and scenario-artifact
reviews retain their specialist owners. Static causal evidence can support a code
finding without claiming reproduction or requiring a separate diagnostic stage.

This is common review. It ships no specialist extensions, including .NET.
Report unavailable requested coverage and preserve target-required gates.

No framework configuration, store, schema, script or Python dependency is
required. Use only permitted target evidence and rules for the intended
behavior. Respond in conversation. Export prose only to an authorized
destination with write permission. `implemented` describes instructions,
without proving invocation, independence, correctness or acceptance.

Choosing an analyzer alone does not request installed knowledge. Before
using installed knowledge, apply the review method's checks.
