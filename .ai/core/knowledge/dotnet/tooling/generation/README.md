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
| `aicf-ct005-contract-tests` | Five xUnit consumer cases against five exact ArchPrecept Contracts 0.3.0 packages | .NET 8 default or `--Framework net10.0` |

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
five published ArchPrecept Contracts at exact version `[0.3.0]`; see the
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

The upstream [0.3.0 templates manual](https://github.com/YuChia-Wei/ArchPrecept/blob/41245bc56c1fbb329306495d726d68422d3763e8/docs/templates.md)
describes `ArchPrecept.Templates@0.3.0`. This mapping is planning under Framework
#558; #566 has no selected shared provider protocol yet. No Framework adapter,
automatic provider selection or generic provider platform is supplied here.
ArchPrecept owns its specialized templates and rules. Framework owns its generic
templates and tools. The target owns customized sources and generated applications.
The first comparison used 0.1.0. Recheck the identity, parameters, output and
project dependencies for the exact package before adopting a new version.

| Capability | Actual 0.3.0 surface and inputs | Dependency / missing integration contract |
|---|---|---|
| Project | `dotnet new ap-starter -n Shop --framework net8.0 --contracts custom` (or `reference`; net10.0 with SDK 10) | SDK template host at generation time. Output pins Analyzer `[0.3.0]` as private build asset; reference mode also pins Domain. Custom mode has target-owned marker, no Contracts runtime. |
| Repository config | `ap-repo-config --profiles core,web-api,adapters,delivery --naming-conventions false` | Emits props + XML, not a merge engine. Preview in an empty directory; target merges existing props, CPM and role mappings. |
| Items | `ap-vo`, `ap-aggregate`, `ap-domain-event`, `ap-repository`, `ap-query-port`, `ap-usecase`, `ap-mapper`, `ap-handler`, `ap-controller`, `ap-boundary-test` | Inspect each `--help` and `--dry-run`. Items need accepted existing types/base/namespace; they do not add all required packages or mapping. Controller needs ASP.NET Core; repository/query need Application when using reference contracts; boundary test needs its test host. |
| Existing-interface fragment | `ap-execute --input-type Shop.Application.PlaceOrderInput --output-type Shop.Application.PlaceOrderOutput -o snippets` | Writes `ExecuteAsync.txt` with required CancellationToken. Insert manually in the existing interface and implement. Missing required arguments fail. No cursor/AST editing contract. |
| Format | Native `dotnet format <project> --verify-no-changes --no-restore` | SDK/project operation independent of template provider. Syntax/whitespace result is not architecture acceptance; target selects apply separately. |
| Analyzer | `ArchPrecept.Analyzers.Core [0.3.0]`, automatic checks for official contracts, optional AdditionalFiles for custom roles and overrides | Published build-time diagnostics; SDK load, config and severity are separate checks. No runtime Contracts dependency required. |
| Rename | No ArchPrecept operation contract | Standalone AICF RefactorTool takes a restored workspace, symbol or position and new name. Preview modifies existing files in a plan. Apply requires the reviewed plan and unchanged inputs. |
| Extract Interface | No ArchPrecept operation contract | Standalone AICF RefactorTool also requires selected members, interface name, namespace and new file. Expect one modification and one creation in the plan. |
| Move Namespace | No ArchPrecept operation contract | In AICF builds with `move-namespace`, select one supported top-level C# type and a destination namespace. Preview the declaration and loaded references together. Files stay in place. AICF v0.25.2 lacks this operation. |
| Other refactorings | No ArchPrecept operation contract for Extract Method, Extract Class or folder-wide moves | Unavailable here. Never infer them from Analyzer loading or a successful rename. |
| Editor interaction | No Rider or VS Code expansion contract in this package | Leave unavailable. A separate client check must cover import, discovery, expansion at the intended cursor, edits and removal for each supported client/version. |

RefactorTool owns its Roslyn dependencies. Select a published native binary for
Windows x64, Linux x64 (glibc) or macOS arm64 with SDK 10. Check the selected
release manifest for availability. AICF v0.25.2 only ships the Windows binary.
Pause concurrent writers before applying a plan, especially on Unix where file
locks are advisory. Neither the generated app nor the templates require RefactorTool or an IDE.

Install the selected published nupkg in an isolated native template hive, using
SDK 8 `ArchPrecept.Templates::0.3.0` or SDK 10
`ArchPrecept.Templates@0.3.0`, then inspect `dotnet new list ap-` and the selected
template's `--help`. Do not install the raw upstream source templates: packing
replaces the package version placeholder. Restore generated projects against
the explicitly chosen feed. The NuGet.org Templates package shares the
Apache-2.0 license and source revision of the five Contracts. The
[feed and license boundaries](../../references/policy-rationale.md#archprecept-030-domain-integration)
also apply here. Inspect template identity/version in the actual package; a
short name alone is insufficient evidence of provider identity.

Provider keys below were read from the actual 0.3.0 package, not inferred from
names. Every identity has prefix `ArchPrecept.Templates.`; the suffix column is
the remaining exact identity. All rows use package version `0.3.0`. `--name`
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

### Checks against the published package

- SDK 8.0.428/net8.0 and SDK 10.0.404/net10.0 generated `ap-starter` in
  reference and custom modes. All four restored from NuGet.org, built and
  printed `Created: Paper` with `dotnet run --no-build -- Paper`.
- On SDK 10, `ap-execute` rejected missing types (exit 102). For the custom
  starter we previewed and added `ap-vo` with its custom marker, then used
  the generated method declaration with `Shop.Application.CreateProductInput`
  and `Shop.Application.CreateProductOutput` in the existing use-case interface
  in place of inheriting the method. The project built, accepted `Paper` and
  rejected an empty name (exit 1).
- An empty template hive rejected `ap-starter` (103). The installed template
  rejected `--framework net9.0` (127). A separate copy of `ap-execute` with
  its own identity and short name emitted a customized method while the
  original still produced identical bytes for identical inputs.
- SDK 10 `dotnet format <custom-project> --verify-no-changes --no-restore`
  passed on the original custom starter. AICF Rename preview on Linux refused
  with `unsupported_host` and no source writes. The earlier Windows rename
  preview used the 0.1.0 starter. Neither that result nor the format check
  verifies refactoring on 0.3.0 or interactive IDE expansion.

### Selection and future adapter acceptance

| Selection state | Required observable behavior |
|---|---|
| Not selected / declined | Framework's existing native templates, SnippetTool and format/refactor tools remain independently usable; no ArchPrecept installation or rule adoption. |
| Selected, not installed | Report exact package/version/tool gap and stop that operation; no silent generic fallback. |
| Selected, incompatible | Fail on unsupported SDK/TFM, unresolved exact packages, bad parameters or failed Analyzer load/configuration; retain diagnostics and repair/reselect explicitly. |
| Selected, available | Generate from verified package/identity, inspect and compile output; run consumer/API and diagnostic controls for the selected use. This does not establish an adapter that #566 has not defined. |
| Target customization | Fork identity/name/shortName in a target-owned directory; retain source/version attribution and compare upstream changes before adopting. Never overwrite managed sources or treat custom output as upstream-maintained. |

For [Framework #566](https://github.com/YuChia-Wei/ai-collaboration-framework/issues/566),
resolve each capability separately. Report the selected source, exact package
and tool versions, working directory, SDK/TFM and operation before execution.
Reject ambiguous identities. Pass typed inputs as separate arguments and keep
snippet output as data. Compare the preview paths and conflicts with the
actual output, retain exit status and diagnostics, and test the generated
consumer. Require a separate reviewed plan for semantic edits.

[ArchPrecept #23](https://github.com/YuChia-Wei/ArchPrecept/issues/23) and
[#28](https://github.com/YuChia-Wei/ArchPrecept/issues/28) cover template and
fragment origins. A future ArchPrecept refactoring provider would need its own
versioned workspace, symbol, preview, apply and refusal contracts. Until both
sides publish compatible operations and pass the corresponding checks, the
native examples above remain standalone.
