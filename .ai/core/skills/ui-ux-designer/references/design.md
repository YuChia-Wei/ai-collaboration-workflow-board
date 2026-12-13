# Design a Web interaction

Start with one person, their starting point, the object they recognize and
what they want to accomplish. State what counts as done and where they can
find the result later. If a missing fact changes who may act, which object
is changed or whether data can be lost, leave that choice open. Offer a
conditional design for the remaining work.

## Show the shortest understandable journey

Use the audience's words. Show where the object sits in navigation, what
it contains and which action is available in its current state. Give a
reason and a next step for an unavailable action where disclosure is safe.
For a separate action page explain how scope is selected, how the person
confirms it and how they return. Compare alternatives when they change
the cost of finding the action or the risk of acting on the wrong item.

Sketch the key moment with realistic content. A text wireframe is enough.
Identify the first thing to read, the primary action, secondary details
and the visual grouping that communicates their relationship. Use the
existing type, spacing, contrast and component conventions. Explain what
moves, wraps or collapses on a narrow screen. Keep identity, result and
recovery reachable with long text, zoom, touch and an on-screen keyboard.
Give hover-only or drag-only actions an accessible alternative.

## Describe the transitions that change what the person can do

For each relevant transition, connect the trigger to visible content,
available actions, focus or announcement, retained input and the next
step. Include the failure that would most mislead the user.

- Distinguish waiting, empty, unavailable and failed states. Keep stale
  results from suggesting that a different object was updated.
- Show required and optional inputs, correction without retyping,
  draft versus saved values, repeated submission and uncertain outcomes.
  Identify what confirms success and what remains after returning.
- Specify names, keyboard order and visible focus. For a modal, choose
  initial focus, contain Tab navigation, give a close control and an
  Escape path, and restore a useful position. Treat background clicks,
  inner whitespace and dragging across the edge separately.

Use [the worked example](trade-offs.md) if dismissal, delayed results or
missing focus targets affect the choice. Ask engineering which facts are
available when. If a constraint changes the experience, describe its
consequence and alternative for the product owner to decide.

End with a task in the user's language that gives the goal without naming
the controls. Say what to observe, including how the person knows they
succeeded. A proposed journey is still untested until someone attempts it.
