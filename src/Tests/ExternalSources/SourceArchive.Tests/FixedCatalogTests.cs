using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using System.Text.Json.Nodes;
using SourceArchive.Files;
using Xunit;

namespace SourceArchive.Tests;

public sealed partial class FixedCatalogTests : IDisposable
{
    private readonly string _rootDir;

    public FixedCatalogTests()
    {
        _rootDir = Path.Combine(Path.GetTempPath(), "fixed-source-catalog-tests-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(_rootDir);
    }

    public void Dispose()
    {
        if (Directory.Exists(_rootDir))
        {
            Directory.Delete(_rootDir, recursive: true);
        }
    }

    [Fact]
    public void Status_Distinguishes_Unconfigured_Missing_And_Confirmed_Zero()
    {
        var unconfigured = GivenUnconfiguredCatalog();
        var missing = GivenConfiguredCatalogWithoutFiles();

        var absent = WhenReadingStatus(unconfigured);
        var unavailable = WhenReadingStatus(missing);
        ThenUnknownCountsDistinguishMissingFromUnconfigured(unconfigured, absent, unavailable);

        var manifest = WhenPublishingAnEmptyCatalog();
        var empty = WhenReadingStatus(missing);
        ThenZeroIsConfirmedAndTheListIsEmpty(missing, manifest, empty);
    }

    [Fact]
    public void Corrupt_Digest_Commit_Mismatch_And_Invalid_Dataset_Fail_Closed()
    {
        var document = GivenVerifiedDocument();

        var invalid = WhenSelectingAnInvalidDataset(document.Reader);
        ThenCatalogRefuses(invalid, "invalid_dataset", 400);

        var blob = WhenReadingTamperedContent(document);
        ThenCatalogRefuses(blob, "digest_mismatch", 503);

        var digest = WhenOpeningModifiedCatalog(document);
        ThenCatalogRefuses(digest, "digest_mismatch", 503);

        var commit = WhenListingCatalogWithMismatchedCommit(document);
        ThenCatalogRefuses(commit, "commit_mismatch", 503);

        var corrupt = WhenReadingBrokenSelection(document.Reader);
        ThenCatalogRefuses(corrupt, "catalog_corrupt", 503);
    }

    [Fact]
    public void List_Query_Facets_Pagination_Excludes_Documents_And_Matches_Unrecorded()
    {
        var catalog = GivenCatalogOf201WorkflowsIncludingTwentyWithoutStatus();

        var page = WhenListingFiveWithUnrecordedStatus(catalog);
        ThenPageOmitsDocumentsAndKeepsCountsAndFacets(catalog, page);

        var filtered = WhenRequestingFiveHundredLegacyMatchesFromOneSource(catalog);
        ThenPageSizeIsCappedAndOneWorkflowMatches(filtered);
    }

    [Fact]
    public void Detail_And_Document_Preserve_Exact_Bytes_Metadata_Deduplication_And_Hash_Isolation()
    {
        var catalog = GivenInstallationAndMinimalWorkflowsWithOriginalDocuments();

        var details = WhenReadingBothWorkflows(catalog);
        ThenMetadataIsPreservedAndWorkItemsAreDeduplicated(details.Installation);
        ThenMissingProjectionUsesRawDetails(details.Minimal);

        var documents = WhenReadingOriginalDocuments(catalog);
        ThenTextAndBinaryBytesArePreserved(catalog, documents);
        ThenMismatchedMissingAndExternalDocumentsStayInaccessible(catalog);
    }

    [Fact]
    public void Source_actions_follow_handoff_active_task_document_and_task_precedence_in_list_and_detail()
    {
        var catalog = GivenCompetingNextActions();

        var actions = WhenListingAndOpeningEachWorkflow(catalog);

        ThenBothViewsAgreeOnHandoffTaskAndDocumentPrecedence(actions);
        ThenUnresolvedStepsAreExcludedFromTaskCount(catalog);
    }

    [Fact]
    public void Pinned_Selection_Switches_Cleanly_And_Supports_Raw_Fallback()
    {
        var selection = GivenTwoDatasetsWithOnlyTheFirstPinned();

        var second = WhenOpeningUnselectedWorkflow(selection);
        ThenCatalogRefuses(second, "dataset_not_found", 404);

        WhenPinningSecondDataset(selection);
        ThenFirstDatasetIsNoLongerAvailable(selection);
        ThenSecondDatasetCanBeReadWithoutProjection(selection);
    }

    private static FixedSourceCatalog GivenUnconfiguredCatalog() => new(null);

    private FixedSourceCatalog GivenConfiguredCatalogWithoutFiles() => new(_rootDir);

    private static JsonObject WhenReadingStatus(FixedSourceCatalog catalog) => catalog.Status();

    private static void ThenUnknownCountsDistinguishMissingFromUnconfigured(FixedSourceCatalog unconfigured,
        JsonObject unconfiguredStatus, JsonObject missingStatus)
    {
        Assert.False(unconfiguredStatus["available"]!.GetValue<bool>());
        Assert.False(unconfiguredStatus["configured"]!.GetValue<bool>());
        Assert.Equal("unconfigured", unconfiguredStatus["state"]!.GetValue<string>());
        Assert.Null(unconfiguredStatus["workflow_count"]);
        Assert.Null(unconfiguredStatus["document_count"]);
        FixedCatalogFault unconfiguredFault = Assert.Throws<FixedCatalogFault>(() => unconfigured.List(null, null, null, null, null, 0, 10));
        Assert.Equal("catalog_unavailable", unconfiguredFault.Code);
        Assert.Equal(503, unconfiguredFault.Status);
        Assert.False(missingStatus["available"]!.GetValue<bool>());
        Assert.True(missingStatus["configured"]!.GetValue<bool>());
        Assert.Equal("missing", missingStatus["state"]!.GetValue<string>());
        Assert.Null(missingStatus["workflow_count"]);
    }

    private string WhenPublishingAnEmptyCatalog()
    {
        string dataset = new('a', 40);
        JsonObject emptyCatalog = new()
        {
            ["source_commit"] = dataset,
            ["workflow_count"] = 0,
            ["document_count"] = 0,
            ["workflows"] = new JsonObject()
        };
        string manifestHash = WriteDataset(_rootDir, dataset, emptyCatalog);
        ActivateDataset(_rootDir, dataset, manifestHash);
        return manifestHash;
    }

    private static void ThenZeroIsConfirmedAndTheListIsEmpty(FixedSourceCatalog missing, string manifestHash, JsonObject zeroStatus)
    {
        Assert.True(zeroStatus["available"]!.GetValue<bool>());
        Assert.True(zeroStatus["projection_available"]!.GetValue<bool>());
        Assert.Equal("empty", zeroStatus["state"]!.GetValue<string>());
        Assert.Equal(0, zeroStatus["workflow_count"]!.GetValue<int>());
        Assert.Equal(0, zeroStatus["document_count"]!.GetValue<int>());
        Assert.Equal(manifestHash, zeroStatus["manifest_hash"]!.GetValue<string>());

        JsonObject emptyList = missing.List(null, null, null, null, null, 0, 10);
        Assert.Equal(0, emptyList["total"]!.GetValue<int>());
        Assert.Empty(emptyList["items"]!.AsArray());
        Assert.False(emptyList["has_more"]!.GetValue<bool>());
    }

    private static Exception? WhenSelectingAnInvalidDataset(FixedSourceCatalog reader)
    {
        return Record.Exception(() => reader.Detail("../" + new string('1', 37), "org/repo", "wf-1"));
    }

    private Exception? WhenReadingTamperedContent(VerifiedDocument document)
    {
        var (reader, dataset, docHex) = document;
        string blobPath = Path.Combine(_rootDir, "datasets", dataset, "blobs", docHex);
        File.WriteAllBytes(blobPath, Encoding.UTF8.GetBytes("tampered"));
        return Record.Exception(() => reader.Document(dataset, "org/repo", "wf-1", "doc-1", 1, docHex));
    }

    private Exception? WhenOpeningModifiedCatalog(VerifiedDocument document)
    {
        var (reader, dataset, _) = document;
        string catalogPath = Path.Combine(_rootDir, "datasets", dataset, "catalog.json");
        File.AppendAllText(catalogPath, " ");
        return Record.Exception(() => reader.Status());
    }

    private Exception? WhenListingCatalogWithMismatchedCommit(VerifiedDocument document)
    {
        var (reader, dataset, _) = document;
        JsonObject mismatchedCommitCatalog = new()
        {
            ["source_commit"] = new string('2', 40),
            ["workflow_count"] = 0,
            ["document_count"] = 0,
            ["workflows"] = new JsonObject()
        };
        string mismatchedHash = WriteDataset(_rootDir, dataset, mismatchedCommitCatalog);
        ActivateDataset(_rootDir, dataset, mismatchedHash);
        return Record.Exception(() => reader.List(null, null, null, null, null, 0, 10));
    }

    private Exception? WhenReadingBrokenSelection(FixedSourceCatalog reader)
    {
        File.WriteAllText(Path.Combine(_rootDir, "active.json"), "{not-json");
        return Record.Exception(() => reader.Status());
    }

    private static void ThenCatalogRefuses(Exception? error, string code, int status)
    {
        var fault = Assert.IsType<FixedCatalogFault>(error);
        Assert.Equal(code, fault.Code);
        Assert.Equal(status, fault.Status);
    }

    private static JsonObject WhenListingFiveWithUnrecordedStatus(FixedSourceCatalog reader) =>
        reader.List(q: null, status: "unrecorded", kind: null, skill: null, source: null, offset: 0, limit: 5);

    private static void ThenPageOmitsDocumentsAndKeepsCountsAndFacets(FixedSourceCatalog reader, JsonObject unrecordedPage)
    {
        Assert.Equal(1752, reader.Status()["document_count"]!.GetValue<int>());
        Assert.Equal(20, unrecordedPage["total"]!.GetValue<int>());
        Assert.Equal(201, unrecordedPage["catalog_total"]!.GetValue<int>());
        Assert.True(unrecordedPage["has_more"]!.GetValue<bool>());
        Assert.Equal(20, unrecordedPage["facets"]!["status"]!["unrecorded"]!.GetValue<int>());

        JsonArray items = unrecordedPage["items"]!.AsArray();
        Assert.Equal(5, items.Count);
        foreach (JsonNode? node in items)
        {
            JsonObject item = node!.AsObject();
            Assert.Null(item["status"]);
            Assert.False(item.ContainsKey("documents"));
            Assert.Equal(9, item["document_count"]!.GetValue<int>());
        }
    }

    private static JsonObject WhenRequestingFiveHundredLegacyMatchesFromOneSource(FixedSourceCatalog reader) =>
        reader.List(q: "wf-005", status: null, kind: "legacy", skill: null, source: "org/beta", offset: 0, limit: 500);

    private static void ThenPageSizeIsCappedAndOneWorkflowMatches(JsonObject bounded)
    {
        Assert.Equal(100, bounded["limit"]!.GetValue<int>());
        Assert.Equal(1, bounded["total"]!.GetValue<int>());
        Assert.False(bounded["has_more"]!.GetValue<bool>());
    }

    private static (JsonObject Installation, JsonObject Minimal) WhenReadingBothWorkflows(InstallationCatalog catalog)
    {
        var reader = catalog.Reader;
        var dataset = catalog.Dataset;
        JsonObject detail = reader.Detail(dataset, "org/board", "install-wf");
        JsonObject minimalDetail = reader.Detail(dataset, "org/board", "minimal-wf");
        return (detail, minimalDetail);
    }

    private static void ThenMetadataIsPreservedAndWorkItemsAreDeduplicated(JsonObject detail)
    {
        Assert.Equal("deferred", detail["status"]!.GetValue<string>());
        Assert.Equal("preserved-value", detail["custom_meta"]!.GetValue<string>());
        Assert.Equal(1, detail["work_item_count"]!.GetValue<int>());
        JsonArray workItems = detail["work_items"]!.AsArray();
        Assert.Equal(2, workItems.Count);
        Assert.Equal("workflows/tasks/ISSUE-354.md", workItems[0]!["path"]!.GetValue<string>());
        Assert.Equal("2026-09-23T16:10:34+00:00", workItems[0]!["updated_at"]!.GetValue<string>());
        Assert.Equal("Review handoff first", detail["next_action"]!["action"]!.GetValue<string>());
    }

    private static void ThenMissingProjectionUsesRawDetails(JsonObject minimalDetail)
    {
        Assert.Null(minimalDetail["status"]);
        Assert.False(minimalDetail.ContainsKey("lifecycle"));
        Assert.False(minimalDetail.ContainsKey("final"));
        Assert.True(minimalDetail["projection_missing"]!.GetValue<bool>());
        Assert.True(minimalDetail["raw_fallback"]!.GetValue<bool>());
    }

    private static (JsonObject Text, JsonObject Binary) WhenReadingOriginalDocuments(InstallationCatalog catalog)
    {
        var (reader, dataset, docAHex, docBHex, _, _, _, _) = catalog;
        JsonObject docA = reader.Document(dataset, "org/board", "install-wf", "doc-a", 1, "sha256:" + docAHex);
        JsonObject docB = reader.Document(dataset, "org/board", "install-wf", "doc-b", 1, docBHex);
        return (docA, docB);
    }

    private static void ThenTextAndBinaryBytesArePreserved(InstallationCatalog catalog, (JsonObject Text, JsonObject Binary) documents)
    {
        var (docA, docB) = documents;
        var exactUtf8Bytes = catalog.Text;
        var nonUtf8Bytes = catalog.Binary;
        Assert.Equal(exactUtf8Bytes, Convert.FromBase64String(docA["content_base64"]!.GetValue<string>()));
        Assert.True(docA["is_utf8"]!.GetValue<bool>());
        Assert.Null(docA["created_at"]);
        Assert.False(docA.ContainsKey("final"));
        Assert.Equal(nonUtf8Bytes, Convert.FromBase64String(docB["content_base64"]!.GetValue<string>()));
        Assert.False(docB["is_utf8"]!.GetValue<bool>());
        Assert.Null(docB["content"]);
    }

    private static void ThenMismatchedMissingAndExternalDocumentsStayInaccessible(InstallationCatalog catalog)
    {
        var (reader, dataset, docAHex, docBHex, missingBlobHex, binaryRefHex, _, _) = catalog;
        FixedCatalogFault isolationFault = Assert.Throws<FixedCatalogFault>(() => reader.Document(dataset, "org/board", "install-wf", "doc-a", 1, docBHex));
        Assert.Equal("document_not_found", isolationFault.Code);
        Assert.Equal(404, isolationFault.Status);

        // Missing raw blob vs binary reference vs missing doc
        FixedCatalogFault missingBlobFault = Assert.Throws<FixedCatalogFault>(() => reader.Document(dataset, "org/board", "install-wf", "doc-missing", 1, missingBlobHex));
        Assert.Equal("raw_content_missing", missingBlobFault.Code);
        Assert.Equal(422, missingBlobFault.Status);

        FixedCatalogFault binaryFault = Assert.Throws<FixedCatalogFault>(() => reader.Document(dataset, "org/board", "install-wf", "doc-ext", 1, binaryRefHex));
        Assert.Equal("binary_reference", binaryFault.Code);
        Assert.Equal(415, binaryFault.Status);

        FixedCatalogFault notFoundFault = Assert.Throws<FixedCatalogFault>(() => reader.Document(dataset, "org/board", "install-wf", "nope", 1, docAHex));
        Assert.Equal("document_not_found", notFoundFault.Code);
        Assert.Equal(404, notFoundFault.Status);
    }

    private static Dictionary<string, JsonObject> WhenListingAndOpeningEachWorkflow((FixedSourceCatalog Reader, string Dataset) catalog)
    {
        var (reader, dataset) = catalog;
        var items = reader.List(null, null, null, null, null, 0, 10)["items"]!.AsArray();
        return items.ToDictionary(node => (string)node!["id"]!, node =>
        {
            var id = (string)node!["id"]!;
            var detail = reader.Detail(dataset, "org/repo", id);
            Assert.True(JsonNode.DeepEquals(detail["next_action"], node["next_action"]));
            return detail["next_action"]!.AsObject();
        });
    }

    private static void ThenBothViewsAgreeOnHandoffTaskAndDocumentPrecedence(Dictionary<string, JsonObject> actions)
    {
        Assert.Equal("Start here", (string?)actions["explicit"]["action"]);
        Assert.Equal("Read plan", (string?)actions["file"]["action"]);
        var active = actions["active"];
        Assert.Equal("Run checks", (string?)active["action"]);
        Assert.Equal("tasks/T1.json", (string?)active["source_path"]);
        Assert.Equal("t1", (string?)active["document_id"]);
        Assert.Equal("current", (string?)actions["item"]["id"]);
        Assert.Equal("Read plan", (string?)actions["document"]["action"]);
        Assert.Equal("Run checks", (string?)actions["task"]["action"]);
        Assert.Equal("Read plan", (string?)actions["unresolved"]["action"]);
        Assert.Equal("Saved handoff", (string?)actions["ranked"]["text"]);
    }

    private static void ThenUnresolvedStepsAreExcludedFromTaskCount((FixedSourceCatalog Reader, string Dataset) catalog)
    {
        var (reader, dataset) = catalog;
        var detail = reader.Detail(dataset, "org/repo", "unresolved");
        Assert.Equal(0, (int)detail["task_count"]!);
        Assert.True((bool)detail["steps"]!["T1"]!["unresolved"]!);
    }

    private static Exception? WhenOpeningUnselectedWorkflow(PinnedCatalog selection)
    {
        var (reader, _, datasetB, _, _, _) = selection;
        return Record.Exception(() => reader.Detail(datasetB, "org/repo", "wf-b"));
    }

    private void WhenPinningSecondDataset(PinnedCatalog selection) => ActivateDataset(_rootDir, selection.Second, selection.Hash);

    private static void ThenFirstDatasetIsNoLongerAvailable(PinnedCatalog selection)
    {
        var (reader, datasetA, _, _, _, _) = selection;
        FixedCatalogFault staleA = Assert.Throws<FixedCatalogFault>(() => reader.Detail(datasetA, "org/repo", "wf-a"));
        Assert.Equal("dataset_not_found", staleA.Code);
        Assert.Equal(404, staleA.Status);
    }

    private static void ThenSecondDatasetCanBeReadWithoutProjection(PinnedCatalog selection)
    {
        var (reader, _, datasetB, hashB, hexB, bytesB) = selection;
        JsonObject statusB = reader.Status();
        Assert.True(statusB["available"]!.GetValue<bool>());
        Assert.False(statusB["projection_available"]!.GetValue<bool>());
        Assert.True(statusB["raw_fallback"]!.GetValue<bool>());
        Assert.Equal(datasetB, statusB["dataset"]!.GetValue<string>());
        Assert.Equal(hashB, statusB["manifest_hash"]!.GetValue<string>());
        Assert.Equal(1, statusB["workflow_count"]!.GetValue<int>());
        JsonObject detailB = reader.Detail(datasetB, "org/repo", "wf-b");
        Assert.True(detailB["projection_missing"]!.GetValue<bool>());
        Assert.True(detailB["raw_fallback"]!.GetValue<bool>());

        JsonObject docB = reader.Document(datasetB, "org/repo", "wf-b", "d", 1, hexB);
        Assert.Equal(bytesB, Convert.FromBase64String(docB["content_base64"]!.GetValue<string>()));
    }
}
