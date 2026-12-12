# .NET generation

For development from a specification or accepted interface, start with the
[development workflow](../development-tools.md). The generation bundle is
optional; use it when a supplied template or fragment fits the selected operation.

To use the release's `generation` bundle, install it with `install-generation.py --project
<project-root>`. It places tools in `.ai/tools/dotnet-generation`. See the
[delivery guide](DELIVERY.md) for directory/package registration, platform
executables, installation diagnostics and tool version/control guidance.

## Choose a generator

| Template | Output | Target |
| --- | --- | --- |
| `aicf-miniapi` | One project with Domain/Application/Infrastructure folders | .NET 10 Minimal API, `/work-items` |
| `aicf-webapi` | Domain, Application, Infrastructure and WebApi projects in a `.slnx` | .NET 10 controller API, `/api/work-items` |
| `aicf-usecase` | Interface, implementation, input and output | C# application item |
| `aicf-class` | One class | C# item |
| `aicf-interface` | One interface | C# item |
| `aicf-domain-contract-tests` | xUnit reconstruction example with its own illustrative domain code | .NET 10 |
| `aicf-ct005-contract-tests` | Five xUnit consumer cases against five exact ArchPrecept Contracts 0.2.0 packages | .NET 8 default or `--Framework net10.0` |

`aicf-usecase` emits a fixed interface/implementation/input/output structure.
It does not read an arbitrary existing interface or derive business behavior
from a specification. Use only the structure accepted by the target; when an
interface already exists, implement its actual contract through a suitable IDE
operation or AI editing, then validate it. Do not create a second interface or
force this template onto a different architecture.

API starters store work items in memory. POST `{"title":"Pack the order"}` to
the route, then GET the response's `Location`. Replace this sample behavior with
the accepted domain behavior. Generated applications have no tool dependency.

`--name` replaces the starter's project names and root namespace; `WorkItem`
and its routes remain a fixed reference feature. The controller starter uses
`<name>.Controllers` and `<name>.Models.*` inside the `<name>.WebApi` project;
the project suffix is not part of those namespaces. Adapt the sample to the
target's naming rules. Both starters use the host's default error behavior:
Minimal API responses can be empty, while `[ApiController]` supplies
ProblemDetails and content-type checks. For example, a POST without body or
Content-Type yields 400 in the Minimal API and 415 in the controller starter.
They do not define a shared production error contract; select one when replacing
the reference feature.

The API starters and package-free domain contract example target `net10.0`.
Item templates emit C# without selecting a project TFM. The optional CT-005
example targets `net8.0` by default or `net10.0` when selected. It restores the
five published ArchPrecept Contracts at exact version `[0.2.0]`; see the
[consumer commands and migration](../../testing/domain-contract-examples.md).

Register either an extracted template directory or the packaged `.nupkg` as
shown in the delivery guide, then use `dotnet new <short-name> --help`.
For items, choose a valid type name and `--namespace`; preview paths with
`--dry-run` and resolve collisions before writing. The namespace defaults to
`Example`; supply the target namespace explicitly. Run a generated WebApi via
`dotnet run --project <output>/WebApi/<name>.WebApi.csproj`.

Choose a template after the target accepts the host or operation boundary and
its dependencies. Use the [Web API setup](../../application-types/web-api/setup.md),
[Use Case contract](../../architecture/ddd-cqrs/usecase-standards.md) or [domain
contract examples](../../testing/domain-contract-examples.md) where applicable.
Generated files belong to the target. Inspect and adapt them, then compile and
verify the affected behavior with the target's selected checks.

## Insert a fragment

[SnippetTool](snippet-tool/README.md) supports `list`, `search`, `inspect` and
`render`. Inspect the context, parameters and usings before rendering. It returns
text; the caller inserts it and validates the affected code.

Available fragments: interface method, string/null/cancellation guards,
constructor assignment, Guid ID, readonly property, domain interfaces and
optional ES aggregate mechanics. ES is selected only by the target's architecture.

Keep custom catalogs outside managed tools and select them with `source`.
For custom native templates, extract the nupkg into a target-owned directory,
change identity/name/shortName, then register that directory. Template sources
and `.template.config` are delivered inside the nupkg and can be extracted as a
complete directory for direct registration without building a new package.

## Optional ArchPrecept provider planning

The upstream [0.1.0 templates manual](https://github.com/YuChia-Wei/ArchPrecept/blob/36cdbb3ec8c68aef769563e10229be2cb74c47cd/docs/templates.md)
describes `ArchPrecept.Templates@0.1.0`. This mapping is planning under Framework
#558; #566 has no selected shared provider protocol yet. No Framework adapter,
automatic provider selection or generic provider platform is supplied here.
ArchPrecept owns its specialized templates/rules; Framework owns its generic
templates/tools; the target owns customized sources and generated applications.

| Capability | Actual 0.1.0 surface and inputs | Dependency / missing integration contract |
|---|---|---|
| Project | `dotnet new ap-starter -n Shop --framework net8.0 --contracts custom` (or `reference`; net10.0 with SDK 10) | SDK template host at generation time. Output pins Analyzer `[0.1.0]` as private build asset; reference mode also pins Domain. Custom mode has target-owned marker, no Contracts runtime. |
| Repository config | `ap-repo-config --profiles core,web-api,adapters,delivery --naming-conventions false` | Emits props + XML, not a merge engine. Preview in an empty directory; target merges existing props, CPM and role mappings. |
| Items | `ap-vo`, `ap-aggregate`, `ap-domain-event`, `ap-repository`, `ap-query-port`, `ap-usecase`, `ap-mapper`, `ap-handler`, `ap-controller`, `ap-boundary-test` | Inspect each `--help` and `--dry-run`. Items need accepted existing types/base/namespace; they do not add all required packages or mapping. Controller needs ASP.NET Core; repository/query need Application when using reference contracts; boundary test needs its test host. |
| Existing-interface fragment | `ap-execute --input-type Shop.Application.PlaceOrderInput --output-type Shop.Application.PlaceOrderOutput -o snippets` | Writes `ExecuteAsync.txt` with required CancellationToken. Insert manually in the existing interface and implement. Missing required arguments fail. No cursor/AST editing contract. |
| Format | Native `dotnet format <project> --verify-no-changes --no-restore` | SDK/project operation independent of template provider. Syntax/whitespace result is not architecture acceptance; target selects apply separately. |
| Analyzer | `ArchPrecept.Analyzers.Core [0.1.0]`, AdditionalFiles + explicit Profile/roles | Published build-time diagnostics; SDK load, config and severity are separate checks. No runtime Contracts dependency required. |
| Semantic refactoring | No published ArchPrecept operation/parameter/result contract | Unavailable as an ArchPrecept provider. Framework's own RefactorTool preview/apply operations stay independent; successful standalone rename does not establish this integration. |
| Editor interaction | Rider project/file/live templates; VS Code snippets | Interactive import/reload/expansion/removal remain unshipped/unverified; Rider is not a required dependency. |

Install the selected published nupkg in an isolated native template hive, using
SDK 8 `ArchPrecept.Templates::0.1.0` or SDK 10
`ArchPrecept.Templates@0.1.0`, then inspect `dotnet new list ap-` and the selected
template's `--help`. Do not install the raw upstream source templates: packing
replaces the package version placeholder. Restore generated projects against
the explicitly chosen feed; [feed and license boundaries](../../references/policy-rationale.md#archprecept-010-optional-integration)
also apply here. Inspect template identity/version in the actual package; a
short name alone is insufficient evidence of provider identity.

Provider keys below were read from the actual 0.1.0 package, not inferred from
names. Every identity has prefix `ArchPrecept.Templates.`; the suffix column is
the remaining exact identity. All rows use package version `0.1.0`. `--name`
selects a valid target identifier; item `--namespace` selects its existing context.

| Short name | Identity suffix | Decisive parameters / context | Output |
|---|---|---|---|
| `ap-starter` | `Starter` | `--contracts reference` (default) or `custom`; `--framework net8.0` (default) or `net10.0` | Console project, Domain/Application sample and Analyzer configuration. |
| `ap-repo-config` | `RepositoryConfiguration` | `--profiles core` default; `--naming-conventions false` default; common project ancestor | `Directory.Build.props`, `archprecept.repository.xml`. |
| `ap-aggregate` | `Aggregate` | `--namespace`; `--id-type` default `global::System.Guid`; `--base` open generic default Domain `AggregateRoot` | Named aggregate class taking the supplied ID. |
| `ap-boundary-test` | `AssemblyBoundary` | `--sourceType`, `--forbiddenType` existing public types; optional namespace | xUnit direct assembly-reference boundary test; no transitive graph claim. |
| `ap-controller` | `Controller` | `--namespace`, `--application` existing UseCase namespace; ASP.NET Core host | Named HTTP controller with request/response conversion. |
| `ap-domain-event` | `DomainEvent` | `--namespace`; `--contract` default Domain `IDomainEvent` | Named event record with supplied EventId/OccurredOn. |
| `ap-execute` | `ExecuteMethod` | Required `--input-type`, `--output-type`; existing interface body insertion context | `ExecuteAsync.txt`; required CancellationToken, fully qualified types. |
| `ap-handler` | `Handler` | `--namespace`, `--application` existing UseCase namespace | Transport command + named thin handler; host wiring remains target-owned. |
| `ap-mapper` | `Mapper` | `--namespace`, `--source-type`, `--target-type` existing types | Named static mapping skeleton; target supplies pure conversion. |
| `ap-query-port` | `QueryPort` | `--namespace`, `--model`; `--id-type` default Guid; `--base` default Application `IQueryRepository` | Named DTO read interface. |
| `ap-repository` | `Repository` | `--namespace`, `--aggregate`; `--id-type` default Guid; `--base` default Application `IAggregateRepository` | Named identity-load/save interface. |
| `ap-usecase` | `UseCase` | `--namespace`; `--input-type`/`--output-type` default `generate`; `--port`/`--base` default `none` | Interface/implementation and selected Input/Output records; behavior initially unimplemented. |
| `ap-vo` | `ScalarValueObject` | `--namespace`; `--contracts reference` default or custom; `--marker IDomainValue`, `--scalar decimal` defaults | Named getter-only scalar VO; custom marker must already exist. |

SDK 8.0.428/net8.0 and SDK 10.0.404/net10.0 generated `ap-starter` in both
reference and custom modes from the downloaded nupkg, then performed anonymous
restore, build and `run --no-build -- Paper`, observing `Created: Paper`.
SDK 10 `ap-execute` refused absent parameters (exit 102) and emitted the expected
text with valid full type names. Native `dotnet format <custom-project>
--verify-no-changes --no-restore` passed separately. Framework RefactorTool's
standalone rename preview on that generated custom project produced two file
changes and no new compiler errors without changing source. ArchPrecept supplies
neither a rename nor extract-method provider operation; Framework's separate
rename/extract-method entrypoints retain their own documented scope, preview and
apply checks. No Rider/VS Code interactive acceptance was performed.

| Selection state | Required observable behavior |
|---|---|
| Not selected / declined | Framework's existing native templates, SnippetTool and format/refactor tools remain independently usable; no ArchPrecept installation or rule adoption. |
| Selected, not installed | Report exact package/version/tool gap and stop that operation; no silent generic fallback. |
| Selected, incompatible | Fail on unsupported SDK/TFM, unresolved exact packages, bad parameters or failed Analyzer load/configuration; retain diagnostics and repair/reselect explicitly. |
| Selected, available | Generate from verified package/identity, inspect and compile output; run consumer/API and diagnostic controls for the selected use. This does not establish an adapter that #566 has not defined. |
| Target customization | Fork identity/name/shortName in a target-owned directory; retain source/version attribution and compare upstream changes before adopting. Never overwrite managed sources or treat custom output as upstream-maintained. |

Future shared integration needs #566 to supply capability IDs, version negotiation,
parameter/context schemas, preview/apply semantics and failure/results. Framework
#558 maps those gaps to upstream [#23](https://github.com/YuChia-Wei/ArchPrecept/issues/23)
and [#28](https://github.com/YuChia-Wei/ArchPrecept/issues/28); those links are
requirements provenance, not proof of delivered cross-repository adapters.
