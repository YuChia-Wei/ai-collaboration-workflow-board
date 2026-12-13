# Worked example: submitting a request

A resident wants a repair to a specific address. Assume the service can
acknowledge a request before assigning a visit. The address is known and a
photo is optional. The following is one design, subject to product decisions.

```text
My homes / 14 Elm Street
Repairs                               [Request repair]
Heating     Received · Awaiting a visit     [Details]
```

Keep the address above the form. On narrow screens put the action below
the address and stack status and details under each repair. Keep the
description and its error visible when the keyboard opens. Provide a
text status and announce changes without moving focus for routine updates.

| Trigger | Observable result | Decision or constraint |
| --- | --- | --- |
| Valid description, no photo | Show the description in the new request after reopening it | Optional input must not discard the request |
| Dismiss an edited form | Offer to resume editing or confirm discard if unsaved work is protected | Background dismissal may suit a reversible draft. A product may instead require explicit close. Pressing inside and releasing outside is a separate gesture |
| Server acknowledges receipt | Show the request under this address as received, with a way to check later | Only a confirmed appointment can support a visit date |
| Connection drops after submission | Preserve input and offer a status check before another attempt | Ask whether the service can identify the first request. If it cannot, agree a recovery path before promising safe retry |
| The invoking row disappears | Restore focus to the matching item if available, otherwise a meaningful list heading | A virtualized list may need to reveal the item first |

Unaided task: “Tell the building manager your heating is broken. Later,
show me what happened and when you expect someone to come.” Observe
whether the resident can find the right home, distinguish receipt from
a scheduled visit and retrieve the same request without help.
