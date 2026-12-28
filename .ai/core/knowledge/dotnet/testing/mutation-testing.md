# Stryker.NET for a selected boundary

Use this optional technique for a specific detection question in a C# target.
Confirm the team's runner, tool version, solution, source and test projects,
allowed operations, budget and output location. Selection of this knowledge
does not install tools or set thresholds. If a required tool is absent, report
that check blocked. A separately authorized manual example can answer a
narrower question. Keep its evidence separate.

## Inclusive date example

A schedule starts on 2026-12-28. An earlier period must end **before** that
date. Each row starts with a fresh schedule at revision 7. Exercise the actual
operation and assert the returned decision and resulting revision.

| End date | Accepted | Revision | Would `StartDate < end` instead of `StartDate <= end` in the rejection guard change the decision? |
| --- | --- | --- | --- |
| 2026-12-27 | yes | 8 | no |
| 2026-12-29 | no | 7 | no |
| 2026-12-28 | no | 7 | yes |

For a standalone experiment compare the first two cases with all three.
Never remove required tests from a team's suite to manufacture a survivor.

## Run and inspect

In this example the test project references `Calendar.csproj`. Its source
file is `Schedule.cs`. From the test project directory, use the target's
approved Stryker.NET entry and a fresh output directory per run. Example
configuration for 5.2.0 with VSTest in a .NET 10 xUnit fixture:

```json
{
  "stryker-config": {
    "project": "Calendar.csproj",
    "mutate": ["**/Schedule.cs"],
    "reporters": ["json", "cleartext"],
    "concurrency": 2,
    "test-runner": "vstest"
  }
}
```

After the target's normal restore, confirm discovery and green tests with
`dotnet test --no-restore`. For a selected local tool, an example invocation is
`dotnet stryker --config-file stryker-config.json --output <fresh-directory>`.
Check the actual matched files. Adapt the invocation to the installed version
and project. Do not propose a full solution scan just because filtering failed.

Read `reports/mutation-report.json` under the run output. In `files`, match the
source revision, file, span, original expression and `replacement` across runs.
IDs can change. Check `status`, `coveredBy` and `killedBy` where available.
Resolve test IDs in the same report's `testFiles`. If data rows share a name,
isolate the replacement and inspect the native failure and row before claiming
which assertion caught it. Record version, scope, exclusions, timings and
limitations alongside the original report. Recheck the clean tests and source.

- **Killed** means a test failed. Confirm why. **Survived** warrants checking
  inputs, history, observations and oracle independence before adding cases.
- **NoCoverage** calls for checking discovery, filtering and reachability.
  **Timeout** can count as detected without the expected assertion failing.
- **CompileError** and **RuntimeError** do not demonstrate a behavioral kill.
  **Ignored**, pending or absent mutations give no positive evidence. Preserve
  the reason and the distinction between an excluded and an ungenerated change.

The score covers the selected population. Compare only compatible runs and
keep counts by status. A high score can coexist with a missed equality case.
The target owns exclusions, thresholds and CI cost. See the official
[configuration](https://stryker-mutator.io/docs/stryker-net/configuration/)
and [metrics](https://stryker-mutator.io/docs/mutation-testing-elements/mutant-states-and-metrics/).
