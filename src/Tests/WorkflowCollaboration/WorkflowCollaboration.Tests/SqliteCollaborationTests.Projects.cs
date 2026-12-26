using System.Text.Json.Nodes;
using ProductRegistry.Applications;
using ProductRegistry.Sqlite;
using WorkflowCollaboration.Domains;

namespace WorkflowCollaboration.Tests;

public sealed partial class SqliteCollaborationTests
{
    [Fact]
    public void ProjectDirectoryShowsTheCurrentNameWhenContinuingAfterARegistryRename()
    {
        var last = GivenAnotherProductAfterTheFirst();

        var firstPage = WhenReadingOneProject();
        var cursor = ThenOnlyTheFirstProjectIsListed(firstPage);

        WhenRegistryRenamesTheProduct(last);
        var nextPage = WhenReadingOneProject(cursor);
        ThenTheFinalProjectHasItsNewNameAndRevision(nextPage, last);
    }

    private Guid GivenAnotherProductAfterTheFirst()
    {
        var last = Guid.Parse("ffffffff-ffff-ffff-ffff-ffffffffffff");
        var receipt = WhenSubmitting(ProjectCommand(last, "project.create", "next-product", 0));
        Assert.True((bool)receipt["accepted"]!);
        return last;
    }

    private JsonObject WhenReadingOneProject(string? cursor = null) =>
        _store.Query(Query("project.list", new JsonObject
        {
            ["store_id"] = "local", ["namespace"] = "personal", ["limit"] = 1, ["cursor"] = cursor
        }), _planner);

    private string ThenOnlyTheFirstProjectIsListed(JsonObject page)
    {
        var row = Assert.Single(page["items"]!.AsArray())!;
        Assert.True(JsonNode.DeepEquals(ProjectRef(_project), row["project_ref"]));
        Assert.Equal(1, (int)row["revision"]!);
        Assert.True((bool)page["has_more"]!);
        return page["cursor"]!.GetValue<string>();
    }

    private static void ThenTheFinalProjectHasItsNewNameAndRevision(JsonObject page, Guid id)
    {
        var row = Assert.Single(page["items"]!.AsArray())!;
        Assert.True(JsonNode.DeepEquals(ProjectRef(id), row["project_ref"]));
        Assert.Equal("門診預約", (string?)row["name"]);
        Assert.Equal(2, (int)row["revision"]!);
        Assert.False((bool)page["has_more"]!);
        Assert.Null(page["cursor"]);
    }

    [Fact]
    public void ProductAndWorkflowReceiptsShareOneScopedOperationIdentity()
    {
        var command = GivenWorkflowWithTheRegistrationOperation();

        var failure = WhenTryingToCommit(command);
        ThenProductOperationCannotBeReusedForAWorkflow(command, failure);

        var other = WhenAnotherProductUsesTheSameOperationId();
        ThenOnlyThatProductHasAWorkflow(other);
    }

    [Fact]
    public void ProjectAndRegistryUseOneProductRevisionAndKeepTheirOwnReceipts()
    {
        var productId = GivenProductCreatedThroughCollaboration();

        var renamed = WhenRegistryRenamesTheProduct(productId);
        ThenBothInterfacesSeeTheSameRevision(productId);

        var stale = GivenRenameAtFirstRevision(productId);
        var refused = WhenSubmitting(stale);
        ThenStaleRenameIsRejected(refused);
        ThenBothInterfacesSeeTheSameRevision(productId);

        WhenCollaborationRenamesAtCurrentRevision(productId);
        ThenBothOriginalReceiptsAreStillAvailable(stale, refused, renamed);
    }

    [Fact]
    public void MissingProjectReceiptRollsBackTheProductRenameAndCanBeRetriedIdempotently()
    {
        var rename = GivenProjectRename("時段管理", expectedRevision: 1);
        GivenCannotSave("receipt");

        var failure = WhenTryingToCommit(rename);
        ThenStorageIsUnavailable(failure);
        ThenRegisteredProductIs("Component", revision: 1);
        ThenProjectOperationIsUnknown(rename);

        WhenWritesResume();
        var receipt = WhenSubmitting(rename);
        ThenRenameIsAcceptedAndReplayable(rename, receipt);
        ThenRegisteredProductIs("時段管理", revision: 2);
    }

    private JsonObject GivenWorkflowWithTheRegistrationOperation() => WorkflowCommand(_project, "W", "register");

    private void ThenProductOperationCannotBeReusedForAWorkflow(JsonObject command, Exception? failure)
    {
        Assert.Equal("operation_payload_conflict", Assert.IsType<CollaborationFault>(failure).Code);
        var query = Query("operation.get", new JsonObject { ["workflow_ref"] = command["workflow_ref"]!.DeepClone(), ["operation_id"] = "register" });
        Assert.Equal("operation_target_mismatch", Assert.Throws<CollaborationFault>(() => _store.Query(query, _planner)).Code);
    }

    private Guid WhenAnotherProductUsesTheSameOperationId()
    {
        var second = Guid.NewGuid();
        _store.Command(ProjectCommand(second, "project.create", "register", 0), _planner);
        _store.Command(WorkflowCommand(second, "W", "first"), _planner);
        return second;
    }

    private void ThenOnlyThatProductHasAWorkflow(Guid second)
    {
        Assert.Empty(_store.Overview(_project)["items"]!.AsArray());
        Assert.Single(_store.Overview(second)["items"]!.AsArray());
    }

    private Guid GivenProductCreatedThroughCollaboration()
    {
        var productId = Guid.NewGuid();
        var create = ProjectCommand(productId, "project.create", "create-project", 0);
        Assert.True((bool)_store.Command(create, _planner)["accepted"]!);
        var registry = new ProductRegistryService(new SqliteProductRegistry(_database));
        Assert.Equal(new ProductSummary(productId, "Component", 1), registry.Get(productId));
        return productId;
    }

    private RegistrationReceipt WhenRegistryRenamesTheProduct(Guid productId)
    {
        var registry = new ProductRegistryService(new SqliteProductRegistry(_database));
        var renameId = Guid.NewGuid();
        var renamed = registry.Change(new ProductChange(productId, renameId, 1, "  門診預約  ", RegistrationAction.Rename));
        Assert.True(renamed.Accepted);
        return renamed;
    }

    private static JsonObject GivenRenameAtFirstRevision(Guid productId) =>
        ProjectCommand(productId, "project.rename", "stale-rename", 1);

    private static void ThenStaleRenameIsRejected(JsonObject refused)
    {
        Assert.False((bool)refused["accepted"]!);
        Assert.Equal("revision_conflict", (string?)refused["error"]);
        Assert.Equal(2, (int)refused["revision"]!);
    }

    private void ThenBothInterfacesSeeTheSameRevision(Guid productId)
    {
        var registry = new ProductRegistryService(new SqliteProductRegistry(_database));
        var read = Query("project.read", new JsonObject { ["project_ref"] = ProjectRef(productId) });
        var current = _store.Query(read, _planner);
        Assert.Equal("門診預約", (string?)current["name"]);
        Assert.Equal(2, (int)current["revision"]!);
        Assert.Equal(new ProductSummary(productId, "門診預約", 2), registry.Get(productId));
    }

    private void WhenCollaborationRenamesAtCurrentRevision(Guid productId)
    {
        var registry = new ProductRegistryService(new SqliteProductRegistry(_database));
        var rename = ProjectCommand(productId, "project.rename", "confirm-rename", 2);
        rename["payload"]!["name"] = "  時段管理  ";
        Assert.True((bool)_store.Command(rename, _planner)["accepted"]!);
        Assert.Equal(new ProductSummary(productId, "時段管理", 3), registry.Get(productId));
    }

    private void ThenBothOriginalReceiptsAreStillAvailable(JsonObject stale, JsonObject refused, RegistrationReceipt renamed)
    {
        var registry = new ProductRegistryService(new SqliteProductRegistry(_database));
        Assert.True(JsonNode.DeepEquals(refused, _store.Command(stale, _planner)));
        Assert.Equal(renamed, registry.FindReceipt(renamed.ProductId, renamed.OperationId));
    }

    private JsonObject GivenProjectRename(string name, int expectedRevision)
    {
        var rename = ProjectCommand(_project, "project.rename", "rename", expectedRevision);
        rename["payload"]!["name"] = name;
        return rename;
    }

    private void ThenRegisteredProductIs(string name, int revision)
    {
        var registry = new ProductRegistryService(new SqliteProductRegistry(_database));
        Assert.Equal(new ProductSummary(_project, name, revision), registry.Get(_project));
    }

    private void ThenProjectOperationIsUnknown(JsonObject rename)
    {
        var operation = Query("project.operation.get", new JsonObject
        {
            ["project_ref"] = ProjectRef(_project),
            ["operation_id"] = rename["operation_id"]!.DeepClone()
        });
        Assert.Equal("unknown", (string?)_store.Query(operation, _planner)["outcome"]);
    }

    private void ThenRenameIsAcceptedAndReplayable(JsonObject rename, JsonObject receipt)
    {
        Assert.True((bool)receipt["accepted"]!);
        Assert.Equal(2, (int)receipt["revision"]!);
        Assert.True(JsonNode.DeepEquals(receipt, WhenSubmitting(rename)));
    }
}
