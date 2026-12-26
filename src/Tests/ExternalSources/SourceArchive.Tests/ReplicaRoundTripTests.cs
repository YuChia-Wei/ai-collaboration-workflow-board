using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Json.Schema;
using Microsoft.Data.Sqlite;
using ProductRegistry.Applications;
using SourceArchive.Domains;
using SourceArchive.Applications;
using ProductRegistry.Sqlite;
using SourceArchive.Sqlite;
using SourceObservation.Applications;
using SourceObservation.Sqlite;
using SqliteSupport;
using Xunit;

namespace SourceArchive.Tests;

public sealed class ReplicaRoundTripTests : IDisposable
{
    private readonly string _folder = Path.Combine(Environment.GetEnvironmentVariable("BOARD_BROWSER_SCRATCH") ?? Path.GetTempPath(), "replica-tests-" + Guid.NewGuid().ToString("N"));
    private readonly BoardDatabase _db;
    private readonly ReplicaService _replica;
    private readonly Guid _product = Guid.NewGuid();
    private readonly Guid _neighbor = Guid.NewGuid();
    private static readonly string Contract = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "contract/schema.json"));
    private static readonly JsonArray Examples = JsonNode.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "contract/examples.json")))!.AsArray();

    public ReplicaRoundTripTests()
    {
        _db = new(Path.Combine(_folder, "replica.sqlite"));
        SqliteProductRegistry.Initialize(_db);
        SqliteSourceReplica.Initialize(_db);
        var registry = new ProductRegistryService(new SqliteProductRegistry(_db));
        foreach (var id in new[] { _product, _neighbor }) registry.Change(new(id, Guid.NewGuid(), 0, "產品", RegistrationAction.Create));
        _replica = new(new SqliteSourceReplica(_db));
    }

    public void Dispose()
    {
        using var connection = new SqliteConnection(new SqliteConnectionStringBuilder { DataSource = Path.Combine(_folder, "replica.sqlite") }.ToString());
        SqliteConnection.ClearPool(connection);
        Directory.Delete(_folder, true);
    }

    private JsonObject Request(string operation, Guid? product = null, string revision = "logical-0001", int expected = 0, string? operationId = null)
    {
        var example = Examples.Single(x => (string?)x!["id"] == operation)!["value"]!.DeepClone().AsObject();
        example["project_ref"]!["store_id"] = "local";
        example["project_ref"]!["project_id"] = (product ?? _product).ToString();
        if (example["payload"]!.AsObject().ContainsKey("source_revision")) example["payload"]!["source_revision"] = revision;
        if (example.ContainsKey("command"))
        {
            example["expected_revision"] = expected;
            example["operation_id"] = operationId ?? Guid.NewGuid().ToString("N");
        }
        return example;
    }

    private static void Matches(string definition, JsonElement value)
    {
        var contract = JsonNode.Parse(Contract)!;
        contract["$ref"] = "#/$defs/" + definition;
        // Each definition uses the same contract ID with a different root $ref.
        var schema = JsonSchema.Build(JsonSerializer.SerializeToElement(contract), new BuildOptions { SchemaRegistry = new() });
        var result = schema.Evaluate(value, new EvaluationOptions { OutputFormat = OutputFormat.List });
        Assert.True(result.IsValid, value.GetRawText() + Environment.NewLine + JsonSerializer.Serialize(result));
    }

    [Fact]
    public void Wrong_route_and_read_only_access_cannot_start_a_replica()
    {
        var request = GivenReplicaStartAndListRequests();

        var rejected = WhenRoutesAreSwappedOrPlanAccessIsMissing(request);
        ThenNoReplicaIsStarted(request, rejected);

        var result = WhenPlannerStartsReplica(request);
        ThenStartIsAccepted(result);
    }

    [Fact]
    public void Observation_and_archive_keep_independent_revisions_and_receipts_for_the_same_product()
    {
        var observation = GivenPartiallyObservedProduct();

        var publication = WhenPublishingReplicaWithTheSameOperationId(observation);
        ThenReplicaAndObservationAreBothAtFirstRevision(observation, publication);

        WhenReplacingObservationWithAnEmptyCompleteList(observation);
        ThenBothReceiptsRemainAvailable(observation, publication);
        ThenOnlyObservationAdvancesAndReplicaBytesAreIntact(observation);
    }

    [Fact]
    public void Contract_examples_publish_and_read_all_eight_queries_with_exact_bytes_and_original_receipt()
    {
        var sample = GivenPublishedContractExamples();

        var capabilities = WhenPlannerAndReaderAskWhatTheyCanDo();
        ThenCapabilitiesRespectPlanAccess(capabilities);

        var early = WhenActivatingBeforeAnyChunksArrive(sample);
        ThenActivationIsRefused(early);

        var receipt = WhenUploadingAndActivating(sample);
        ThenReceiptCanBeReadAndReplayed(sample, receipt);
        ThenAllPublishedViewsPreserveManifestAndBytes(sample);

        var withoutNewUpload = WhenActivatingWithoutAnotherUpload();
        ThenActivationIsRefused(withoutNewUpload);
    }

    [Fact]
    public void Published_oversize_map_key_does_not_leave_a_permanent_empty_page()
    {
        var projection = GivenPublishedMapWithOversizedFirstKey();

        var first = WhenReadingOneTask();
        ThenFirstTaskIsTruncatedWithinBudget(projection, first.Page);

        var last = WhenReadingFollowingTask(first);
        ThenRemainingTaskIsReachable(projection.Digest, last);
    }

    [Fact]
    public void Paths_are_limited_to_1024_unicode_characters_before_looking_up_an_existing_version()
    {
        var path = GivenPublishedReplicaAndMissingPathOf1024Characters();

        var missing = WhenReadingPath(path);
        var tooLong = WhenReadingPath(path + "x");

        ThenOnlyTheLongerPathFailsValidation(missing, tooLong);
    }

    [Fact]
    public async Task Only_one_competing_activation_advances_head_and_staged_versions_do_not_replace_published_data()
    {
        var activations = GivenPublishedVersionAndTwoStagedSuccessors();

        var before = WhenReadingVersionsBeforeActivation();
        ThenOnlyOriginalVersionIsVisible(before);

        var results = await WhenActivationsCompete(activations);
        ThenOneWinsAndBothResultsCanBeReplayed(activations, results);
        ThenOriginalStaysReadableAndHeadAdvancesOnce();
    }

    [Fact]
    public void Failed_batch_is_atomic_and_byte_budget_reports_the_exact_remaining_chunk()
    {
        var upload = GivenStagedTwoChunkFile();

        var failure = WhenSendingAnInvalidBatch(upload);
        ThenBatchIsRejected(failure);

        WhenResendingOnlyFirstChunk(upload);
        ThenActivationFailsAndOriginalVersionRemainsPublished(upload);

        WhenUploadingLastChunkAndActivating(upload);
        var first = WhenRequestingBothChunksWithLimitedBudget();
        ThenOnlySecondChunkRemains(upload.File, first.Page);

        var last = WhenRequestingRemainingChunk(first);
        ThenLastChunkCompletesTheFile(upload.File, last);
    }

    [Fact]
    public void Project_owner_page_size_and_operation_identity_are_independent()
    {
        GivenTwoPublishedSources();

        var next = WhenRequestingOneSourcePerPage();
        ThenContinuationIsBoundToProductOwnerAndPageSize(next);

        var operation = WhenStagingAnotherVersion();
        ThenNeighborCannotFindTheOperation();
        ThenReusedOperationAndReadOnlyActivationAreRejected(operation);
    }

    private JsonNode Execute(JsonObject command, string owner = "local-owner", bool canPlan = true)
    {
        var write = command.ContainsKey("command");
        var input = JsonSerializer.SerializeToElement(command);
        Matches(write ? "command" : "query", input);
        var access = new ReplicaAccess(owner, new JsonObject { ["subject_id"] = "local", ["kind"] = "human", ["binding_id"] = "fixed" }, true, canPlan);
        var instance = write ? _replica.Command(input, access) : _replica.Query(input, access);
        var output = JsonSerializer.SerializeToElement(instance);
        Matches(write ? "receipt" : "result_" + ((string)command["query"]!).Replace('.', '_'), output);
        return output.Deserialize<JsonNode>()!;
    }

    private void Publish(Guid product, string revision, int expected, string actor = "local-owner")
    {
        foreach (var op in new[] { "replica.begin", "replica.chunk.put", "replica.activate" })
            Assert.True((bool)Execute(Request(op, product, revision, expected), actor)["accepted"]!);
    }

    private sealed record Requests(JsonElement Command, JsonElement Query, ReplicaAccess Access);

    private Requests GivenReplicaStartAndListRequests()
    {
        var command = JsonSerializer.SerializeToElement(Request("replica.begin"));
        var query = JsonSerializer.SerializeToElement(Request("replica.list"));
        var access = new ReplicaAccess("local-owner", new JsonObject { ["binding_id"] = "fixed" }, true, true);
        return new Requests(command, query, access);
    }

    private Exception?[] WhenRoutesAreSwappedOrPlanAccessIsMissing(Requests requests)
    {
        var (command, query, access) = requests;
        return [
            Record.Exception(() => _replica.Query(command, access)),
            Record.Exception(() => _replica.Command(query, access)),
            Record.Exception(() => _replica.Command(command, access with { CanPlan = false }))
        ];
    }

    private void ThenNoReplicaIsStarted(Requests requests, Exception?[] failures)
    {
        Assert.Equal("invalid_schema", Assert.IsType<ReplicaFault>(failures[0]).Code);
        Assert.Equal("invalid_schema", Assert.IsType<ReplicaFault>(failures[1]).Code);
        Assert.Equal("plan_required", Assert.IsType<ReplicaFault>(failures[2]).Code);
        Assert.Empty(_replica.Query(requests.Query, requests.Access)["items"]!.AsArray());
    }

    private JsonNode WhenPlannerStartsReplica(Requests request) =>
        JsonSerializer.SerializeToNode(_replica.Command(request.Command, request.Access))!;

    private static void ThenStartIsAccepted(JsonNode result) => Assert.True((bool)result["accepted"]!);

    private sealed record Observation(SqliteProductCatalog Catalog, CatalogReceipt Receipt);

    private Observation GivenPartiallyObservedProduct()
    {
        SqliteProductCatalog.Initialize(_db);
        var catalog = new SqliteProductCatalog(_db);
        var operation = Guid.NewGuid();
        const string time = "2026-12-12T10:00:00.000Z";
        var partial = catalog.Replace(_product, operation, 0, new("partial", time,
            [new("repo", "issue", 12, "調查時區", "v5", time, "open", null)]), "local-owner");
        Assert.True(partial.Accepted);
        Assert.Empty(Execute(Request("replica.list"))["items"]!.AsArray());
        return new Observation(catalog, partial);
    }

    private (JsonObject Request, JsonNode Receipt) WhenPublishingReplicaWithTheSameOperationId(Observation observation)
    {
        var operation = observation.Receipt.OperationId;
        Execute(Request("replica.begin"));
        Execute(Request("replica.chunk.put"));
        var publish = Request("replica.activate", operationId: operation.ToString());
        var receipt = Execute(publish);
        return (publish, receipt);
    }

    private void ThenReplicaAndObservationAreBothAtFirstRevision(Observation observation, (JsonObject Request, JsonNode Receipt) publication)
    {
        var catalog = observation.Catalog;
        var receipt = publication.Receipt;
        Assert.True((bool)receipt["accepted"]!);
        Assert.Equal(1, (int)receipt["revision"]!);
        var observed = catalog.Read(_product);
        Assert.Equal(1, observed.Revision);
        Assert.Equal("partial", observed.Coverage);
        Assert.Equal("v5", Assert.Single(observed.Pbis).SourceVersion);
    }

    private void WhenReplacingObservationWithAnEmptyCompleteList(Observation observation)
    {
        var catalog = observation.Catalog;
        const string time = "2026-12-12T10:00:00.000Z";
        var empty = catalog.Replace(_product, Guid.NewGuid(), 1, new("complete", time, []), "local-owner");
        Assert.True(empty.Accepted);
    }

    private void ThenBothReceiptsRemainAvailable(Observation observation, (JsonObject Request, JsonNode Receipt) publication)
    {
        var (catalog, partial) = observation;
        var operation = partial.OperationId;
        var (publish, receipt) = publication;
        Assert.Equal(partial, catalog.Find(_product, operation));
        Assert.True(JsonNode.DeepEquals(receipt, Execute(publish)));
    }

    private void ThenOnlyObservationAdvancesAndReplicaBytesAreIntact(Observation observation)
    {
        var catalog = observation.Catalog;
        var replaced = catalog.Read(_product);
        Assert.Equal(2, replaced.Revision);
        Assert.Equal("complete", replaced.Coverage);
        Assert.Empty(replaced.Pbis);
        var head = Assert.Single(Execute(Request("replica.list"))["items"]!.AsArray())!;
        Assert.Equal(1, (int)head["revision"]!);
        Assert.Equal("logical-0001", (string?)head["source_revision"]);
        var file = Execute(Request("replica.file.chunk"));
        Assert.Equal("sample\n", Encoding.UTF8.GetString(Convert.FromBase64String((string)file["content_base64"]!)));
    }

    private sealed record ContractUpload(JsonObject Start, JsonObject Chunk, JsonObject Publish);

    private ContractUpload GivenPublishedContractExamples()
    {
        var start = Request("replica.begin");
        var chunk = Request("replica.chunk.put");
        var publish = Request("replica.activate", operationId: "publish");
        return new ContractUpload(start, chunk, publish);
    }

    private (JsonNode Planner, JsonNode Reader) WhenPlannerAndReaderAskWhatTheyCanDo() =>
        (Execute(Request("replica.capabilities")), Execute(Request("replica.capabilities"), canPlan: false));

    private static void ThenCapabilitiesRespectPlanAccess((JsonNode Planner, JsonNode Reader) capabilities)
    {
        Assert.Equal(8, capabilities.Planner["queries"]!.AsArray().Count);
        Assert.Empty(capabilities.Reader["commands"]!.AsArray());
    }

    private Exception? WhenActivatingBeforeAnyChunksArrive(ContractUpload sample)
    {
        var start = sample.Start;
        Assert.Equal(0, (int)Execute(start)["revision"]!);
        Assert.Empty(Execute(Request("replica.list"))["items"]!.AsArray());
        return Record.Exception(() => Execute(sample.Publish));
    }

    private static void ThenActivationIsRefused(Exception? error) => Assert.IsType<ReplicaFault>(error);

    private JsonNode WhenUploadingAndActivating(ContractUpload sample)
    {
        var (_, chunk, publish) = sample;
        Assert.Equal(0, (int)Execute(chunk)["revision"]!);
        return Execute(publish);
    }

    private void ThenReceiptCanBeReadAndReplayed(ContractUpload sample, JsonNode receipt)
    {
        var publish = sample.Publish;
        Assert.True((bool)receipt["accepted"]!);
        Assert.Equal(1, (int)receipt["revision"]!);
        Assert.True(JsonNode.DeepEquals(receipt, Execute(publish)));
        var get = Request("replica.operation.get");
        get["payload"]!["operation_id"] = "publish";
        Assert.True(JsonNode.DeepEquals(receipt, Execute(get)["receipt"]));
    }

    private void ThenAllPublishedViewsPreserveManifestAndBytes(ContractUpload sample)
    {
        var start = sample.Start;
        var list = Execute(Request("replica.list"))["items"]!.AsArray();
        Assert.Equal("logical-0001", (string?)Assert.Single(list)!["source_revision"]);
        var read = Execute(Request("replica.read"));
        Assert.Equal(1, (int)read["file_count"]!);
        Assert.Equal(7, (int)read["total_bytes"]!);
        var manifest = Execute(Request("replica.manifest"));
        var metadata = read["metadata"]!.DeepClone();
        metadata["files"] = manifest["files"]!.DeepClone();
        Assert.True(JsonNode.DeepEquals(start["payload"]!["manifest"], metadata));
        var file = Execute(Request("replica.file.chunk"));
        Assert.Equal("sample\n", Encoding.UTF8.GetString(Convert.FromBase64String((string)file["content_base64"]!)));
        var batch = Execute(Request("replica.chunks.read"));
        Assert.Equal((string?)file["chunk_hash"], (string?)Assert.Single(batch["chunks"]!.AsArray())!["chunk_hash"]);
        Assert.False((bool)batch["has_more"]!);
        var board = Execute(Request("replica.board"));
        Assert.True((bool)board["complete"]!);
        Assert.Equal("source-board/1", (string?)board["projection_version"]);
    }

    private Exception? WhenActivatingWithoutAnotherUpload() =>
        Record.Exception(() => Execute(Request("replica.activate", expected: 1)));

    private (string Digest, string Path) GivenPublishedMapWithOversizedFirstKey()
    {
        var map = new JsonObject
        {
            [new string('a', 270_000)] = new JsonObject { ["id"] = "first" },
            ["z"] = new JsonObject { ["id"] = "last" }
        };
        var bytes = JsonSerializer.SerializeToUtf8Bytes(new JsonObject { ["tasks"] = map });
        static string Hash(byte[] data) => "sha256:" + Convert.ToHexStringLower(SHA256.HashData(data));
        const string path = "tasks/map.json";
        // Keep the independent manifest fixture in canonical property order.
        var manifest = new JsonObject
        {
            ["files"] = new JsonArray(new JsonObject { ["mode"] = "100644", ["path"] = path, ["sha256"] = Hash(bytes), ["size"] = bytes.Length }),
            ["source"] = new JsonObject { ["id"] = "framework-sqlite" },
            ["workflow"] = new JsonObject { ["id"] = "WF-001", ["status"] = "active", ["title"] = "Sample" }
        };
        string digest = Hash(JsonSerializer.SerializeToUtf8Bytes(manifest));
        var begin = Request("replica.begin");
        begin["payload"]!["manifest"] = manifest;
        begin["payload"]!["manifest_hash"] = digest;
        Assert.True((bool)Execute(begin)["accepted"]!);
        int index = 0;
        foreach (var chunk in bytes.Chunk(49_152))
        {
            var put = Request("replica.chunk.put");
            put["payload"]!["chunks"] = new JsonArray(new JsonObject
            {
                ["index"] = index++,
                ["path"] = path,
                ["content_base64"] = Convert.ToBase64String(chunk),
                ["chunk_hash"] = Hash(chunk)
            });
            Assert.True((bool)Execute(put)["accepted"]!);
        }
        var activate = Request("replica.activate");
        activate["payload"]!["manifest_hash"] = digest;
        Assert.True((bool)Execute(activate)["accepted"]!);
        return (digest, path);
    }

    private (JsonObject Request, JsonNode Page) WhenReadingOneTask()
    {
        var request = Request("replica.board");
        request["payload"]!["limit"] = 1;
        var page = Execute(request);
        return (request, page);
    }

    private static void ThenFirstTaskIsTruncatedWithinBudget((string Digest, string Path) projection, JsonNode page)
    {
        var (digest, path) = projection;
        Assert.Equal(digest, (string?)page["manifest_hash"]);
        Assert.InRange(JsonSerializer.SerializeToUtf8Bytes(page).Length, 1, 260_000);
        var first = Assert.Single(page["tasks"]!.AsArray())!;
        Assert.Equal("first", (string?)first["id"]);
        Assert.True((bool)first["details_truncated"]!);
        Assert.Equal(path, (string?)first["source_path"]);
        Assert.True((bool)page["has_more"]!);
    }

    private JsonNode WhenReadingFollowingTask((JsonObject Request, JsonNode Page) first)
    {
        var (request, page) = first;
        request["payload"]!["offset"] = page["tasks"]!.AsArray().Count;
        return Execute(request);
    }

    private static void ThenRemainingTaskIsReachable(string digest, JsonNode final)
    {
        Assert.Equal(digest, (string?)final["manifest_hash"]);
        Assert.Equal("last", (string?)Assert.Single(final["tasks"]!.AsArray())!["id"]);
        Assert.False((bool)final["has_more"]!);
    }

    private string GivenPublishedReplicaAndMissingPathOf1024Characters()
    {
        Publish(_product, "logical-0001", 0);
        var path = string.Concat(Enumerable.Repeat("𠮷", 1024));
        return path;
    }

    private Exception? WhenReadingPath(string path)
    {
        var query = Request("replica.file.chunk");
        query["payload"]!["path"] = path;
        var access = new ReplicaAccess("local-owner",
            new JsonObject { ["subject_id"] = "local", ["kind"] = "human", ["binding_id"] = "fixed" }, true, true);
        return Record.Exception(() => _replica.Query(JsonSerializer.SerializeToElement(query), access));
    }

    private static void ThenOnlyTheLongerPathFailsValidation(Exception? missing, Exception? tooLong)
    {
        Assert.Equal(404, Assert.IsType<ReplicaFault>(missing).Status);
        Assert.Equal("invalid_path", Assert.IsType<ReplicaFault>(tooLong).Code);
    }

    private JsonObject[] GivenPublishedVersionAndTwoStagedSuccessors()
    {
        Publish(_product, "r1", 0);
        foreach (var op in new[] { "replica.begin", "replica.chunk.put" })
            foreach (var revision in new[] { "r2", "r3" }) Execute(Request(op, revision: revision, expected: 1));
        var commands = new[] { Request("replica.activate", revision: "r2", expected: 1), Request("replica.activate", revision: "r3", expected: 1) };
        return commands;
    }

    private (JsonArray Versions, Exception? StagedRead) WhenReadingVersionsBeforeActivation()
    {
        var versions = Execute(Request("replica.list"))["items"]!.AsArray();
        var stagedRead = Record.Exception(() => Execute(Request("replica.read", revision: "r3")));
        return (versions, stagedRead);
    }

    private static void ThenOnlyOriginalVersionIsVisible((JsonArray Versions, Exception? StagedRead) before)
    {
        Assert.Equal("r1", (string?)Assert.Single(before.Versions)!["source_revision"]);
        Assert.IsType<ReplicaFault>(before.StagedRead);
    }

    private async Task<JsonNode[]> WhenActivationsCompete(JsonObject[] commands)
    {
        var start = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var tasks = commands.Select(async command =>
        {
            await start.Task;
            return Execute(command);
        }).ToArray();
        start.SetResult();
        return await Task.WhenAll(tasks);
    }

    private void ThenOneWinsAndBothResultsCanBeReplayed(JsonObject[] commands, JsonNode[] results)
    {
        Assert.Single(results, r => (bool)r["accepted"]!);
        var refused = Assert.Single(results, r => !(bool)r["accepted"]!);
        Assert.Equal("revision_conflict", (string?)refused["error"]);
        for (int i = 0; i < results.Length; i++) Assert.True(JsonNode.DeepEquals(results[i], Execute(commands[i])));
    }

    private void ThenOriginalStaysReadableAndHeadAdvancesOnce()
    {
        Assert.Equal(1, (int)Execute(Request("replica.read", revision: "r1"))["revision"]!);
        var updated = (int)Execute(Request("replica.list"))["items"]![0]!["revision"]!;
        Assert.Equal(2, updated);
    }

    private sealed record Upload(byte[] File, JsonObject Put, JsonObject Activate);

    private Upload GivenStagedTwoChunkFile()
    {
        Publish(_product, "r1", 0);
        var file = new byte[2 * 49152];
        Array.Fill(file, (byte)'a', 0, 49152);
        Array.Fill(file, (byte)'b', 49152, 49152);
        static string Hash(byte[] bytes) => "sha256:" + Convert.ToHexStringLower(SHA256.HashData(bytes));
        var manifest = new JsonObject
        {
            ["files"] = new JsonArray(new JsonObject { ["mode"] = "100644", ["path"] = "binary.dat", ["sha256"] = Hash(file), ["size"] = file.Length }),
            ["source"] = new JsonObject { ["id"] = "framework-sqlite" },
            ["workflow"] = new JsonObject { ["id"] = "WF-001", ["status"] = "active", ["title"] = "Sample" }
        };
        // The contract's canonical key order is explicit in this ASCII-only test vector.
        var manifestHash = Hash(Encoding.UTF8.GetBytes(manifest.ToJsonString()));
        var begin = Request("replica.begin", revision: "large", expected: 1);
        begin["payload"]!["manifest"] = manifest; begin["payload"]!["manifest_hash"] = manifestHash;
        Execute(begin);
        var put = Request("replica.chunk.put", revision: "large", expected: 1);
        var activation = Request("replica.activate", revision: "large", expected: 1);
        activation["payload"]!["manifest_hash"] = manifestHash;
        return new Upload(file, put, activation);
    }

    private static JsonObject Chunk(int index, byte[] content)
    {
        static string Hash(byte[] bytes) => "sha256:" + Convert.ToHexStringLower(SHA256.HashData(bytes));
        return new JsonObject
        {
            ["path"] = "binary.dat",
            ["index"] = index,
            ["content_base64"] = Convert.ToBase64String(content),
            ["chunk_hash"] = Hash(content)
        };
    }

    private Exception? WhenSendingAnInvalidBatch(Upload upload)
    {
        var (file, put, _) = upload;
        put["payload"]!["chunks"] = new JsonArray(Chunk(0, file[49152..]), Chunk(3, file[..49152]));
        return Record.Exception(() => Execute(put));
    }

    private static void ThenBatchIsRejected(Exception? failure) => Assert.IsType<ReplicaFault>(failure);

    private void WhenResendingOnlyFirstChunk(Upload upload)
    {
        var (file, put, _) = upload;
        put["payload"]!["chunks"] = new JsonArray(Chunk(0, file[..49152]));
        Execute(put);
    }

    private void ThenActivationFailsAndOriginalVersionRemainsPublished(Upload upload)
    {
        var activation = upload.Activate;
        Assert.Throws<ReplicaFault>(() => Execute(activation));
        Assert.Equal("r1", (string?)Execute(Request("replica.list"))["items"]![0]!["source_revision"]);
    }

    private void WhenUploadingLastChunkAndActivating(Upload upload)
    {
        var (file, put, activation) = upload;
        put["operation_id"] = "put-last";
        put["payload"]!["chunks"] = new JsonArray(Chunk(1, file[49152..]));
        Execute(put);
        Assert.Equal(2, (int)Execute(activation)["revision"]!);
    }

    private (JsonObject Request, JsonNode Page) WhenRequestingBothChunksWithLimitedBudget()
    {
        var read = Request("replica.chunks.read", revision: "large");
        read["payload"]!["refs"] = new JsonArray(new JsonObject { ["path"] = "binary.dat", ["index"] = 0 }, new JsonObject { ["path"] = "binary.dat", ["index"] = 1 });
        read["payload"]!["max_response_bytes"] = 70000;
        var first = Execute(read);
        return (read, first);
    }

    private static void ThenOnlySecondChunkRemains(byte[] file, JsonNode first)
    {
        Assert.True((bool)first["has_more"]!);
        Assert.Equal(1, (int)Assert.Single(first["remaining"]!.AsArray())!["index"]!);
        Assert.Equal(file[..49152], Convert.FromBase64String((string)Assert.Single(first["chunks"]!.AsArray())!["content_base64"]!));
    }

    private JsonNode WhenRequestingRemainingChunk((JsonObject Request, JsonNode Page) limited)
    {
        var (read, first) = limited;
        read["payload"]!["refs"] = first["remaining"]!.DeepClone();
        return Execute(read);
    }

    private static void ThenLastChunkCompletesTheFile(byte[] file, JsonNode last)
    {
        Assert.False((bool)last["has_more"]!);
        Assert.Empty(last["remaining"]!.AsArray());
        Assert.Equal(file[49152..], Convert.FromBase64String((string)Assert.Single(last["chunks"]!.AsArray())!["content_base64"]!));
    }

    private void GivenTwoPublishedSources()
    {
        Publish(_product, "r1", 0);
        foreach (var op in new[] { "replica.begin", "replica.chunk.put", "replica.activate" })
        {
            var request = Request(op, revision: "r1");
            request["payload"]!["source_id"] = "zz";
            Execute(request);
        }
    }

    private JsonObject WhenRequestingOneSourcePerPage()
    {
        var list = Request("replica.list");
        list["payload"]!["limit"] = 1;
        var page = Execute(list);
        list["payload"]!["cursor"] = page["cursor"]!.DeepClone();
        return list;
    }

    private void ThenContinuationIsBoundToProductOwnerAndPageSize(JsonObject list)
    {
        Assert.Single(Execute(list)["items"]!.AsArray());
        Assert.Throws<ReplicaFault>(() => Execute(list, "second-owner"));
        list["payload"]!["limit"] = 2;
        Assert.Throws<ReplicaFault>(() => Execute(list));
        list["payload"]!["limit"] = 1;
        list["project_ref"]!["project_id"] = _neighbor.ToString();
        Assert.Throws<ReplicaFault>(() => Execute(list));
        Assert.Empty(Execute(Request("replica.list", _neighbor))["items"]!.AsArray());
    }

    private JsonObject WhenStagingAnotherVersion()
    {
        var command = Request("replica.begin", revision: "r4", expected: 1, operationId: "saved");
        Execute(command);
        return command;
    }

    private void ThenNeighborCannotFindTheOperation()
    {
        var get = Request("replica.operation.get", _neighbor);
        get["payload"]!["operation_id"] = "saved";
        Assert.Equal("unknown", (string?)Execute(get)["outcome"]);
    }

    private void ThenReusedOperationAndReadOnlyActivationAreRejected(JsonObject command)
    {
        command["expected_revision"] = 0;
        Assert.Throws<ReplicaFault>(() => Execute(command));
        Assert.Throws<ReplicaFault>(() => Execute(Request("replica.activate"), canPlan: false));
    }
}
