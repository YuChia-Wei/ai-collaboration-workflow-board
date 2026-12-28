# Target-Owned Analyzer Starting-Point Recipe

Evidence tier: `reference-only`.

## Run the aggregate clock example

To explore `AGGREGATE-CLOCK-001` before choosing a provider, materialize the
[test project](../examples/aggregate-clock/ClockExample.csproj.template),
[analyzer](../examples/aggregate-clock/OrderClockAnalyzer.cs.template) and
[cases](../examples/aggregate-clock/OrderClockTests.cs.template) in a new
directory. The example uses .NET 10, Roslyn 5.0.0 and xUnit. From this
`recipes` directory, run in PowerShell with an SDK that can test .NET 10:

```powershell
$exampleDir = New-Item -ItemType Directory -Path (Read-Host 'New example directory') -ErrorAction Stop
Get-ChildItem -File ../examples/aggregate-clock/*.template | ForEach-Object {
    Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $exampleDir.FullName $_.BaseName)
}
dotnet test (Join-Path $exampleDir.FullName 'ClockExample.csproj') --logger 'console;verbosity=detailed'
```

Choose a fresh directory outside managed files for the destination when using
an installed copy. The three tests compile a sample and run the analyzer in
memory. They check the example warning `EXCLOCK001` at the exact
`System.DateTime.UtcNow` access in `Sales.Order`, a clock read in the
application with a supplied value in the same order type, and an unrelated
property named `UtcNow`. The analyzer binds the BCL property and the selected
type by symbol. Other aggregates and clock APIs require their own selection.
The positive test prints the Roslyn diagnostic with its source location.
The harness supplies the analyzer instance directly. Roslyn's analyzer-authoring
checks may also report RS1001 (compiler discovery) and RS2008 (release tracking)
while building this test-only project.

Review the business path separately. A domain event DTO default can take a
second observation; a parameterless UUIDv7 factory can embed another instant.
Trace whether an adapter forwards an established time or chooses the business
time itself. Pure audit and delivery identifiers have their own semantics.
The tests cannot establish which writes represent separate business facts or
whether replay preserves a stored time.

## Start a target-owned analyzer

For an Engineering Guardrails fallback, record the diagnostic subset from
[the reference mapping](../diagnostic-mapping.yaml) in the
[selection template](../templates/provider-selection.template.yaml).
Teams using only ArchPrecept can skip this flow and the receipt steps below.

Copy these files into a target-owned path only after the target records its
selection decision:

- [`../templates/minimal-diagnostic-analyzer.cs.template`](../templates/minimal-diagnostic-analyzer.cs.template)
- [`../templates/minimal-diagnostic-analyzer-test.cs.template`](../templates/minimal-diagnostic-analyzer-test.cs.template)
- [`../templates/code-fix-decision.md`](../templates/code-fix-decision.md)

They are deliberately incomplete reference material. Replacing placeholders,
choosing compiler and test dependencies, creating project structure, wiring
selected projects, and deciding severity remain target-owned work. The
framework neither writes target source nor selects a provider on copy.

The analyzer test template preserves explicit Given / When / Then steps. The
target must add positive, negative, exception, and false-positive coverage for
each selected rule. DBA labels are compatibility names only; canonical standards
remain the semantic owners.

## Provider Availability Gate

Read [`../provider-contract.yaml`](../provider-contract.yaml) before treating
an Engineering Guardrails selection as executable.

- `not-selected` is the default capability gap; fallback templates remain
  available and no installation is inferred.
- `declined` records an explicit target decision without changing the official
  recommendation.
- `selected-unavailable` prohibits execution until exact provider identity,
  fresh readiness, and compatibility evidence exist.
- `synthetic-readiness-proven` proves only a schema transition. It does not
  prove real-provider execution.

## Evidence Required For an Active Claim

- a target decision naming selected diagnostics and exceptions;
- exact provider identity and delivery evidence selected by that target;
- separately typed and digested readiness, compatibility, and execution
  receipts;
- implementation and test commit;
- applied target-owned wiring and severity configuration;
- exact validation outcomes against the claimed target commit; and
- a compatibility and rollback statement.

Without all of that evidence, report the target state as `not-selected`,
`selected-unavailable`, or `unresolved`; do not infer activation from this
directory.
