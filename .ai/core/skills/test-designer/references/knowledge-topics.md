# Select test knowledge by question

Use this map for `design` or `review` only within the current operation's
[verified access](knowledge.md). [Package metadata](../skill-package.yaml)
owns the exact allowlist. Each resource needs its own applicable binding and
selectors. Read only the topic needed for the question.

| Question | Optional source |
| --- | --- |
| Which BDD topic is relevant? | Common BDD index if needed. Use discovery for rules and unknowns, formulation for examples and oracles, automation for execution mapping, Gherkin for requested syntax. The library renewal story is illustrative. |
| What can a domain, application or delivery example prove? | Common `member:bdd/architecture-boundaries.md` |
| Does an adopted .NET rule require a business scenario or permit a technical 3A check? | .NET `member:testing/test-standards.md` section 3.1 contrasts dispatch with integer division. For review probes, see `member:testing/test-scenario-review.md`. |
| How should a selected formal Test Spec preserve design and product boundaries during authoring or migration? | .NET `member:testing/test-spec-guide.md` |
| When and where should a target use a `.feature` file? | .NET `member:testing/gherkin-feature-storage.md` |
| Why did a mutation survive, or how is the selected tool used? | Common `member:references/mutation-testing.md` for diagnosis or .NET `member:testing/mutation-testing.md` for the tool example |
| What must reach implementation? | Common `member:references/TEST-DESIGN-HANDOFF-CONTRACT.md` for general design or `member:references/GWT-TEST-HANDOFF-CONTRACT.md` for GWT steps and Then mappings |

A complete technical request needs no BDD prerequisite. Select each .NET
guide independently. A handoff does not automatically require both contracts.
