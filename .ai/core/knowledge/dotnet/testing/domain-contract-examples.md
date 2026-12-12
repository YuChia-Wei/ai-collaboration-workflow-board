# Domain contract test templates

Generate an illustrative xUnit project to explore the
[reconstruction cases](reconstruction-and-projector-cases.md). The examples help
targets design their own tests and choose their domain contracts and APIs.

## Package-free domain example

The six cases cover replay without pending events, confirmation of new facts,
reconstruction of a Plan with nested state, and rejection of absent, incomplete
or unsupported histories. The generated project includes self-contained
illustrative domain code and uses xUnit and BDDfy. Discard a partially restored
instance after replay fails. The optional CT-005 example verifies the published
API's stronger replay guards.

Use the .NET 10 SDK and the unified template package in the installed
generation bundle. Follow the [generation delivery guide](../tooling/generation/DELIVERY.md)
to locate the package. From a framework source checkout you can also select
`src/tools/dotnet/generation/dotnet-new` as the template source.
Generate into a disposable directory with an isolated native template hive.

```powershell
$templateSource = (Resolve-Path '<path-to-AICF.Dotnet.Templates.nupkg>').Path
$work = New-Item -ItemType Directory -Path (
    Join-Path ([IO.Path]::GetTempPath()) "aicf-domain-contracts-$([Guid]::NewGuid().ToString('N'))")
$hive = Join-Path $work.FullName 'hive'
$output = Join-Path $work.FullName 'package-free'

dotnet new install $templateSource --debug:custom-hive $hive
dotnet new aicf-domain-contract-tests --name Sample.DomainContracts --output $output --debug:custom-hive $hive
dotnet test (Join-Path $output 'Sample.DomainContracts.csproj') -c Release
```

## Optional ArchPrecept 0.2.0 consumer

`aicf-ct005-contract-tests` selects the five Contracts packages at exact NuGet
version `[0.2.0]`. It targets `net8.0` by default; `--Framework net10.0` selects
the other supported consumer target. Use the corresponding installed SDK and
runtime. The template does not install an SDK or Analyzer. Package-free and
custom contracts remain valid; selecting .NET knowledge does not select packages.

The five xUnit cases exercise replay without pending events, repeated-load
rejection, pending/confirmation, failed replay poisoning, non-ES editable event
buffers, Application dispatcher/publisher ports without a broker or persistence adapter.
The publisher test observes the default metadata overload forwarding to the
single-argument method; it does not establish deduplication or broker delivery.
Query-reader/projector behavior is checked separately by the linked Analyzer controls.
See the [stable compatibility mapping](../references/policy-rationale.md#archprecept-020-domain-integration)
for package identity, API, roles, feed, license and evidence boundaries.

From the isolated template hive above, generate the stable example and use an
explicit anonymous source configuration. Keep the destination and package cache
under a caller-selected disposable directory.

```powershell
$output = Join-Path $work.FullName 'stable-ct005'
$nugetConfig = Join-Path $work.FullName 'NuGet.Config'
@'
<configuration>
  <packageSources><clear /><add key="nuget.org" value="https://api.nuget.org/v3/index.json" /></packageSources>
</configuration>
'@ | Set-Content $nugetConfig

dotnet new aicf-ct005-contract-tests --name Sample.Ct005Contracts --Framework net8.0 --output $output --debug:custom-hive $hive
$project = Join-Path $output 'Sample.Ct005Contracts.csproj'
dotnet restore $project --configfile $nugetConfig --packages (Join-Path $work.FullName 'packages') --no-cache
dotnet build $project -c Release --no-restore
dotnet test $project -c Release --no-build --no-restore
```

Generate separately with `--Framework net10.0` under SDK 10 to check that
consumer target. Inspect `obj/project.assets.json` for exact resolved versions
and the package dependency closure. The five Contracts packages depend only on
other selected Contracts, with no broker, ORM, DI, outbox implementation or
Analyzer dependency; the test runner's own dependencies are separate.

### Migration from the preview example

Previously generated projects remain target-owned. Replace the manual DLL
references and `RequirePublishedContracts` target with exact stable package
references from a newly generated example. Remove `PublishedContractsDir`.
Stable ES implements `IDomainEventSource`, not `IDomainEventBuffer`; the old
`ClearDomainEvents` call no longer compiles. Assert capability separation instead.
`LoadFromHistory`, `Apply`, `DomainEvents`, `Version`, `When` and
`MarkChangesAsCommitted(int)` keep the observed lifecycle behavior. Replay must
start after derived initialization; a failed transition leaves a poisoned,
partially changed instance that must be discarded. Storage must atomically append
the captured batch against the expected revision before confirming its total
event count. A timeout/unknown append outcome needs caller reconciliation; no
confirmation should be guessed. These tests simulate confirmation and do not
prove any event-store transaction.

### Historical 0.0.3-preview evidence

The previous DLL-based template was verified against the following fixed source
and published artifacts. These observations retain their original version and
do not establish stable-package validation. Use the historical Framework source
at `479a70597732dbccc5ae7a47750c7fcb771b3bec` if reproducing that old template.

This template exercises the lifecycle of the fixed
[CT-005 API](https://github.com/YuChia-Wei/ArchPrecept/blob/fdc1f9ff3934c769047f797803abc8614290e889/docs/product/event-sourcing-contract.md)
and [ES implementation](https://github.com/YuChia-Wei/ArchPrecept/blob/fdc1f9ff3934c769047f797803abc8614290e889/src/Contracts/ArchPrecept.Contracts.Domain.EventSourcing/EsAggregateRoot.cs).
The three cases cover committed state after replay, confirmation of a pending
batch, and rejection of reuse after failed replay. The append outcome is
represented by the caller's confirmation step. Event-store atomicity and
transport recovery are outside these cases.

The historical example used the .NET 8 runtime and exact published assemblies from
ArchPrecept.Contracts.Domain and ArchPrecept.Contracts.Domain.EventSourcing
`0.0.3-preview`. The [owner's release record](https://github.com/YuChia-Wei/ArchPrecept/blob/main/docs/releases/0.0.3-preview.md)
records build source `fdc1f9ff3934c769047f797803abc8614290e889` and the following
package digests.

| Exact package | SHA-256 |
| --- | --- |
| ArchPrecept.Contracts.Domain.0.0.3-preview.nupkg | `ceb5c5985a0ee61a00572dc6948ab9b187fe2c6d557249f0482626b0f62e3026` |
| ArchPrecept.Contracts.Domain.EventSourcing.0.0.3-preview.nupkg | `a0a222ada35ecbc4787b69f9a900640bc4469fe847c7144040799710a710c74d` |

The [published build artifact](https://github.com/YuChia-Wei/ArchPrecept/actions/runs/39812215279/artifacts/12441085472)
has ZIP digest `d07b031ee633859b604f007abd20ecca682104f4a723bfb1a9e552cf01712c7b`.
That historical run verified the two packages, preserved their licenses and extracted them into
`domain/` and `eventsourcing/` under an explicit local directory. The historical
project required both `lib/net8.0` DLLs and restored the test runner dependencies
through ordinary NuGet configuration.

The current template uses stable packages; historical DLL inputs are not a
fallback when a selected stable package cannot be restored.
