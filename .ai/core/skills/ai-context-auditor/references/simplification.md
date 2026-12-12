# Assessing instructions for simplification

Read the selected project-owned AGENTS.md, CLAUDE.md or directly referenced
rule. For each material candidate, cite the passage and ask which decision an
agent might make differently without it. Explain the evidence for keeping,
combining, loading on demand or removing it, and what remains uncertain. Keep
the recommendation read-only. Keeping the current text is a valid outcome.

- **Repeated rules.** Identify the authoritative text. Compare triggers,
  scope, exceptions and precedence. Check how an agent starting at each
  relevant entry would reach the complete rule after consolidation.
- **Unconditional reading.** Identify the decision that needs the document.
  If a guide is needed only when preparing a release, suggest that trigger
  and its entry link. Check that the agent can recognize the trigger before
  it needs the guide.
- **Workarounds for a previous model.** State the original failure and the
  expected behavior without the workaround. To assess that hypothesis, select
  a task that exposed the failure. Compare the original and candidate text in
  fresh sessions with the same target model, tools and initial project state.
  Observe the relevant decision and task outcome. Label an unrun comparison
  as a hypothesis and limit any result to the cases actually observed.
  Fewer words, another model's behavior or one successful run cannot establish
  a general improvement.
- **Team decisions.** Identify who may act, under what condition and with
  whose approval. A model that stopped after merging in a trial supplies no
  authority to remove the team's separate release approval.

For an equivalent wording change, comparing the sources and entry paths is
sufficient. Reserve behavioral trials for claims that depend on model behavior.
