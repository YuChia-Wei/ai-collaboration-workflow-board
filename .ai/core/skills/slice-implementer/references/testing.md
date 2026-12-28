# Choose a check for the risk

Use the smallest credible native test. Explain which real interaction a
smaller test would miss. Keep required integration evidence separate from
isolated results. Weigh additional detection against false failures and
maintenance cost.

## Test boundaries

A shell may launch native tests. Use a custom runner or cross-language
component wrapper only for a concrete facility gap. Browser and load tools
can test their intended interactions. Large integration, end-to-end,
usability, full installation, upgrade or costly AI checks need an affected
boundary or explicit user request or accepted criterion. Avoid expanding
one check to a full matrix by default.

## Test-first work

Reproduce defects or check incrementally when useful. For TDD retain the
discovered case failing for the intended behavior, the same case passing
and the post-refactor rerun. Missing tools, environment failures and zero
discovery cannot establish Red. An already green case provides regression
evidence. Preserve genuine test-first history.

## Mutation

Only for an authorized mutation check, isolate one plausible wrong change.
Compare clean and altered runs of the same case. Trace the failed assertion
or explain survival. Correct gaps in fixtures, oracles or assertions and
repeat the pair. Verify restoration and exclude the mutant from delivery.
Distinguish failed checks from unavailable tools and undiscovered tests.

For selected knowledge, follow the calling operation's
[knowledge protocol](knowledge.md) before using
`member:references/mutation-testing.md` for survivors or
`member:testing/mutation-testing.md` for tool reports under the allowed binding.
