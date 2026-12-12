using System;
using System.Collections.Generic;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using SourceCatalog.Files;
using Xunit;

namespace SourceCatalog.Tests;

public sealed class FixedCatalogTests : IDisposable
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
        FixedSourceCatalog unconfigured = new(null);
        JsonObject unconfiguredStatus = unconfigured.Status();
        Assert.False(unconfiguredStatus["available"]!.GetValue<bool>());
        Assert.False(unconfiguredStatus["configured"]!.GetValue<bool>());
        Assert.Equal("unconfigured", unconfiguredStatus["state"]!.GetValue<string>());
        Assert.Null(unconfiguredStatus["workflow_count"]);
        Assert.Null(unconfiguredStatus["document_count"]);
        FixedCatalogFault unconfiguredFault = Assert.Throws<FixedCatalogFault>(() => unconfigured.List(null, null, null, null, null, 0, 10));
        Assert.Equal("catalog_unavailable", unconfiguredFault.Code);
        Assert.Equal(503, unconfiguredFault.Status);

        FixedSourceCatalog missing = new(_rootDir);
        JsonObject missingStatus = missing.Status();
        Assert.False(missingStatus["available"]!.GetValue<bool>());
        Assert.True(missingStatus["configured"]!.GetValue<bool>());
        Assert.Equal("missing", missingStatus["state"]!.GetValue<string>());
        Assert.Null(missingStatus["workflow_count"]);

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

        JsonObject zeroStatus = missing.Status();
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

    [Fact]
    public void Corrupt_Digest_Commit_Mismatch_And_Invalid_Dataset_Fail_Closed()
    {
        string dataset = new('1', 40);
        byte[] rawDoc = Encoding.UTF8.GetBytes("# Verified Doc\n");
        string docHex = WriteBlob(_rootDir, dataset, rawDoc);

        JsonObject catalog = new()
        {
            ["source_commit"] = dataset,
            ["workflow_count"] = 1,
            ["document_count"] = 1,
            ["workflows"] = new JsonObject
            {
                ["wf-1"] = CreateWorkflow(dataset, "org/repo", "wf-1", "wf/1", "done", "feature", "coder", new JsonObject
                {
                    ["doc-1"] = CreateDoc("doc-1", "README.md", "wf/1/README.md", false, 1, "sha256:" + docHex)
                })
            }
        };

        string manifestHash = WriteDataset(_rootDir, dataset, catalog);
        ActivateDataset(_rootDir, dataset, manifestHash);
        FixedSourceCatalog reader = new(_rootDir);

        FixedCatalogFault invalidDatasetFault = Assert.Throws<FixedCatalogFault>(() => reader.Detail("../" + new string('1', 37), "org/repo", "wf-1"));
        Assert.Equal("invalid_dataset", invalidDatasetFault.Code);
        Assert.Equal(400, invalidDatasetFault.Status);

        // Corrupt blob bytes on disk -> digest_mismatch
        string blobPath = Path.Combine(_rootDir, "datasets", dataset, "blobs", docHex);
        File.WriteAllBytes(blobPath, Encoding.UTF8.GetBytes("tampered"));
        FixedCatalogFault blobFault = Assert.Throws<FixedCatalogFault>(() => reader.Document(dataset, "org/repo", "wf-1", "doc-1", 1, docHex));
        Assert.Equal("digest_mismatch", blobFault.Code);
        Assert.Equal(503, blobFault.Status);

        // Tamper catalog.json without updating active.json -> digest_mismatch
        string catalogPath = Path.Combine(_rootDir, "datasets", dataset, "catalog.json");
        File.AppendAllText(catalogPath, " ");
        FixedCatalogFault catalogDigestFault = Assert.Throws<FixedCatalogFault>(() => reader.Status());
        Assert.Equal("digest_mismatch", catalogDigestFault.Code);
        Assert.Equal(503, catalogDigestFault.Status);

        // Commit mismatch authenticated by manifest_hash -> commit_mismatch
        JsonObject mismatchedCommitCatalog = new()
        {
            ["source_commit"] = new string('2', 40),
            ["workflow_count"] = 0,
            ["document_count"] = 0,
            ["workflows"] = new JsonObject()
        };
        string mismatchedHash = WriteDataset(_rootDir, dataset, mismatchedCommitCatalog);
        ActivateDataset(_rootDir, dataset, mismatchedHash);
        FixedCatalogFault commitFault = Assert.Throws<FixedCatalogFault>(() => reader.List(null, null, null, null, null, 0, 10));
        Assert.Equal("commit_mismatch", commitFault.Code);
        Assert.Equal(503, commitFault.Status);

        // Corrupt active.json -> catalog_corrupt
        File.WriteAllText(Path.Combine(_rootDir, "active.json"), "{not-json");
        FixedCatalogFault corruptFault = Assert.Throws<FixedCatalogFault>(() => reader.Status());
        Assert.Equal("catalog_corrupt", corruptFault.Code);
        Assert.Equal(503, corruptFault.Status);
    }

    [Fact]
    public void List_Query_Facets_Pagination_Excludes_Documents_And_Matches_Unrecorded()
    {
        string dataset = new('a', 40);
        JsonObject workflows = new();

        for (int i = 0; i < 201; i++)
        {
            string id = $"wf-{i:D3}";
            string? status = i < 20 ? null : (i % 2 == 0 ? "in_progress" : "deferred");
            string kind = i < 20 ? "legacy" : "feature";
            string skill = i % 3 == 0 ? "architect" : "implementer";
            string repo = i % 2 == 0 ? "org/alpha" : "org/beta";
            JsonObject docs = new();
            int count = i < 144 ? 9 : 8;
            for (int j = 1; j <= count; j++)
            {
                string docId = $"d{j}";
                string hash = Sha256Hex(Encoding.UTF8.GetBytes($"{id}-{docId}"));
                docs[docId] = CreateDoc(docId, $"{docId}.md", $"{id}/{docId}.md", false, 1, "sha256:" + hash);
            }

            workflows[id] = CreateWorkflow(dataset, repo, id, $"workflows/{id}", status, kind, skill, docs);
        }

        JsonObject catalog = new()
        {
            ["source_commit"] = dataset,
            ["workflow_count"] = 201,
            ["document_count"] = 1752,
            ["workflows"] = workflows
        };
        string manifestHash = WriteDataset(_rootDir, dataset, catalog);
        ActivateDataset(_rootDir, dataset, manifestHash);

        FixedSourceCatalog reader = new(_rootDir);
        JsonObject unrecordedPage = reader.List(q: null, status: "unrecorded", kind: null, skill: null, source: null, offset: 0, limit: 5);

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

        JsonObject bounded = reader.List(q: "wf-005", status: null, kind: "legacy", skill: null, source: "org/beta", offset: 0, limit: 500);
        Assert.Equal(100, bounded["limit"]!.GetValue<int>());
        Assert.Equal(1, bounded["total"]!.GetValue<int>());
        Assert.False(bounded["has_more"]!.GetValue<bool>());
    }

    [Fact]
    public void Detail_And_Document_Preserve_Exact_Bytes_Metadata_Deduplication_And_Hash_Isolation()
    {
        string dataset = new('c', 40);
        byte[] exactUtf8Bytes = new byte[] { 0xEF, 0xBB, 0xBF }
            .Concat(Encoding.UTF8.GetBytes("Line1\r\nLine2\r\n"))
            .ToArray();
        byte[] nonUtf8Bytes = new byte[] { 0xFF, 0xFE, 0x00, 0x01, 0x80 };

        string docAHex = WriteBlob(_rootDir, dataset, exactUtf8Bytes);
        string docBHex = WriteBlob(_rootDir, dataset, nonUtf8Bytes);
        string missingBlobHex = Sha256Hex(Encoding.UTF8.GetBytes("absent-file"));
        string binaryRefHex = Sha256Hex(Encoding.UTF8.GetBytes("external-attachment"));

        JsonObject wfInstallation = CreateWorkflow(dataset, "org/board", "install-wf", "workflows/install", "deferred", "install", "ops", new JsonObject
        {
            ["doc-a"] = CreateDoc("doc-a", "notes.md", "workflows/install/notes.md", false, 1, "sha256:" + docAHex),
            ["doc-b"] = CreateDoc("doc-b", "raw.bin", "workflows/install/raw.bin", false, 1, "sha256:" + docBHex),
            ["doc-missing"] = CreateDoc("doc-missing", "gone.md", "workflows/install/gone.md", false, 1, "sha256:" + missingBlobHex),
            ["doc-ext"] = CreateDoc("doc-ext", "diagram.png", "workflows/install/diagram.png", true, 1, "sha256:" + binaryRefHex)
        });
        wfInstallation["custom_meta"] = "preserved-value";
        wfInstallation["work_items"] = new JsonArray
        {
            new JsonObject
            {
                ["id"] = "ISSUE-354",
                ["path"] = "legacy/dup/ISSUE-354.md",
                ["updated_at"] = "2026-09-23T16:10:34+00:00",
                ["status"] = "deferred"
            },
            new JsonObject
            {
                ["id"] = "ISSUE-354",
                ["path"] = "workflows/tasks/ISSUE-354.md",
                ["updated_at"] = "2026-09-23T16:10:34+00:00",
                ["status"] = "deferred"
            },
            new JsonObject
            {
                ["id"] = "TASK-UNRES",
                ["unresolved"] = true
            }
        };
        wfInstallation["referenced_work_items"] = new JsonArray { "https://github.com/org/board/issues/999" };
        wfInstallation["handoffs"] = new JsonArray
        {
            new JsonObject
            {
                ["action"] = "Review handoff first",
                ["source_path"] = "workflows/install/handoff.md"
            }
        };

        JsonObject wfMinimal = new()
        {
            ["id"] = "minimal-wf",
            ["status"] = null,
            ["source"] = new JsonObject
            {
                ["repo"] = "org/board",
                ["commit"] = dataset,
                ["path"] = "workflows/minimal"
            },
            ["documents"] = new JsonObject
            {
                ["snap"] = CreateDoc("snap", "snap.md", "workflows/minimal/snap.md", false, 1, "sha256:" + docAHex)
            }
        };

        JsonObject catalog = new()
        {
            ["source_commit"] = dataset,
            ["workflow_count"] = 2,
            ["document_count"] = 5,
            ["workflows"] = new JsonObject
            {
                ["install-wf"] = wfInstallation,
                ["minimal-wf"] = wfMinimal
            }
        };
        string manifestHash = WriteDataset(_rootDir, dataset, catalog);
        ActivateDataset(_rootDir, dataset, manifestHash);

        FixedSourceCatalog reader = new(_rootDir);

        // FT-S01 checks
        JsonObject detail = reader.Detail(dataset, "org/board", "install-wf");
        Assert.Equal("deferred", detail["status"]!.GetValue<string>());
        Assert.Equal("preserved-value", detail["custom_meta"]!.GetValue<string>());
        Assert.Equal(1, detail["work_item_count"]!.GetValue<int>());
        JsonArray workItems = detail["work_items"]!.AsArray();
        Assert.Equal(2, workItems.Count);
        Assert.Equal("workflows/tasks/ISSUE-354.md", workItems[0]!["path"]!.GetValue<string>());
        Assert.Equal("2026-09-23T16:10:34+00:00", workItems[0]!["updated_at"]!.GetValue<string>());
        Assert.Equal("Review handoff first", detail["next_action"]!["action"]!.GetValue<string>());

        // FT-S02 checks: no fabricated lifecycle/final, status null, created_at null
        JsonObject minimalDetail = reader.Detail(dataset, "org/board", "minimal-wf");
        Assert.Null(minimalDetail["status"]);
        Assert.False(minimalDetail.ContainsKey("lifecycle"));
        Assert.False(minimalDetail.ContainsKey("final"));
        Assert.True(minimalDetail["projection_missing"]!.GetValue<bool>());
        Assert.True(minimalDetail["raw_fallback"]!.GetValue<bool>());

        // Exact UTF-8 bytes with BOM + CRLF
        JsonObject docA = reader.Document(dataset, "org/board", "install-wf", "doc-a", 1, "sha256:" + docAHex);
        Assert.Equal(exactUtf8Bytes, Convert.FromBase64String(docA["content_base64"]!.GetValue<string>()));
        Assert.True(docA["is_utf8"]!.GetValue<bool>());
        Assert.Null(docA["created_at"]);
        Assert.False(docA.ContainsKey("final"));

        // Exact non-UTF-8 bytes
        JsonObject docB = reader.Document(dataset, "org/board", "install-wf", "doc-b", 1, docBHex);
        Assert.Equal(nonUtf8Bytes, Convert.FromBase64String(docB["content_base64"]!.GetValue<string>()));
        Assert.False(docB["is_utf8"]!.GetValue<bool>());
        Assert.Null(docB["content"]);

        // Hash isolation: doc-a cannot read doc-b's hash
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

    [Fact]
    public void Source_actions_follow_handoff_active_task_document_and_task_precedence_in_list_and_detail()
    {
        string dataset = new('7', 40);
        JsonObject workflows = new();
        string hash = WriteBlob(_rootDir, dataset, "source"u8.ToArray());
        JsonObject Case(string id, string status)
        {
            var step = new JsonObject
            {
                ["task_id"] = "T1", ["status"] = status, ["next_step"] = "Run checks",
                ["source_path"] = "tasks/T1.json", ["source_document_id"] = "t1"
            };
            var doc = CreateDoc("plan", "plan.md", "notes/plan.md", false, 1, hash);
            doc["next_action"] = "Read plan";
            var workflow = CreateWorkflow(dataset, "org/repo", id, id, "active", "feature", "dev",
                new JsonObject { ["plan"] = doc });
            workflow["steps"] = new JsonObject { ["T1"] = step };
            workflow["work_items"] = new JsonArray(new JsonObject { ["url"] = "https://github.com/org/repo/issues/1" });
            workflow["next_action"] = new JsonObject { ["action"] = "Old fallback", ["priority"] = 3 };
            workflows[id] = workflow;
            return workflow;
        }
        Case("explicit", "in_progress")["handoffs"] = new JsonArray(new JsonObject
            { ["action"] = "Start here", ["source_path"] = "handoff.md" });
        var handoffFile = Case("file", "in_progress");
        handoffFile["documents"]!["plan"]!["category"] = "handoff";
        Case("active", "in_progress");
        var explicitItem = Case("item", "todo");
        explicitItem["work_items"]!.AsArray().Add(new JsonObject { ["id"] = "current", ["status"] = "doing" });
        Case("document", "todo");
        var remaining = Case("task", "todo");
        remaining["documents"]!["plan"]!.AsObject().Remove("next_action");
        remaining["next_action"] = null;
        var unresolved = Case("unresolved", "in_progress");
        unresolved["steps"]!["T1"]!["unresolved"] = true;
        var ranked = Case("ranked", "in_progress");
        ranked["next_action"] = new JsonObject { ["text"] = "Saved handoff", ["priority"] = 0, ["path"] = "$.next_step" };
        var data = new JsonObject { ["source_commit"] = dataset, ["workflows"] = workflows };
        ActivateDataset(_rootDir, dataset, WriteDataset(_rootDir, dataset, data));
        var reader = new FixedSourceCatalog(_rootDir);
        var items = reader.List(null, null, null, null, null, 0, 10)["items"]!.AsArray();
        JsonObject Action(string id)
        {
            var detail = reader.Detail(dataset, "org/repo", id);
            var item = items.Single(node => (string?)node!["id"] == id)!;
            Assert.True(JsonNode.DeepEquals(detail["next_action"], item["next_action"]));
            return detail["next_action"]!.AsObject();
        }

        Assert.Equal("Start here", (string?)Action("explicit")["action"]);
        Assert.Equal("Read plan", (string?)Action("file")["action"]);
        var active = Action("active");
        Assert.Equal("Run checks", (string?)active["action"]);
        Assert.Equal("tasks/T1.json", (string?)active["source_path"]);
        Assert.Equal("t1", (string?)active["document_id"]);
        Assert.Equal("current", (string?)Action("item")["id"]);
        Assert.Equal("Read plan", (string?)Action("document")["action"]);
        Assert.Equal("Run checks", (string?)Action("task")["action"]);
        Assert.Equal("Read plan", (string?)Action("unresolved")["action"]);
        Assert.Equal("Saved handoff", (string?)Action("ranked")["text"]);
        var detail = reader.Detail(dataset, "org/repo", "unresolved");
        Assert.Equal(0, (int)detail["task_count"]!);
        Assert.True((bool)detail["steps"]!["T1"]!["unresolved"]!);
    }

    [Fact]
    public void Pinned_Selection_Switches_Cleanly_And_Supports_Raw_Fallback()
    {
        string datasetA = new('a', 40);
        string datasetB = new('b', 40);
        byte[] bytesA = Encoding.UTF8.GetBytes("Dataset A content\n");
        byte[] bytesB = Encoding.UTF8.GetBytes("Dataset B raw fallback\n");
        string hexA = WriteBlob(_rootDir, datasetA, bytesA);
        string hexB = WriteBlob(_rootDir, datasetB, bytesB);

        JsonObject catalogA = new()
        {
            ["source_commit"] = datasetA,
            ["workflow_count"] = 1,
            ["document_count"] = 1,
            ["workflows"] = new JsonObject
            {
                ["wf-a"] = CreateWorkflow(datasetA, "org/repo", "wf-a", "a/path", "in_progress", "task", "dev", new JsonObject
                {
                    ["d"] = CreateDoc("d", "a.md", "a/path/a.md", false, 1, "sha256:" + hexA)
                })
            }
        };

        // Dataset B has unreliable projection count (declared 99 != actual 1) -> raw fallback
        JsonObject catalogB = new()
        {
            ["source_commit"] = datasetB,
            ["workflow_count"] = 99,
            ["document_count"] = 1,
            ["workflows"] = new JsonObject
            {
                ["wf-b"] = CreateWorkflow(datasetB, "org/repo", "wf-b", "b/path", null, null, null, new JsonObject
                {
                    ["d"] = CreateDoc("d", "b.md", "b/path/b.md", false, 1, "sha256:" + hexB)
                })
            }
        };

        string hashA = WriteDataset(_rootDir, datasetA, catalogA);
        string hashB = WriteDataset(_rootDir, datasetB, catalogB);
        ActivateDataset(_rootDir, datasetA, hashA);

        FixedSourceCatalog reader = new(_rootDir);
        Assert.Equal(datasetA, reader.Status()["dataset"]!.GetValue<string>());
        Assert.Equal("wf-a", reader.Detail(datasetA, "org/repo", "wf-a")["id"]!.GetValue<string>());

        FixedCatalogFault unpinnedB = Assert.Throws<FixedCatalogFault>(() => reader.Detail(datasetB, "org/repo", "wf-b"));
        Assert.Equal("dataset_not_found", unpinnedB.Code);
        Assert.Equal(404, unpinnedB.Status);

        // Switch active dataset to B
        ActivateDataset(_rootDir, datasetB, hashB);

        JsonObject statusB = reader.Status();
        Assert.True(statusB["available"]!.GetValue<bool>());
        Assert.False(statusB["projection_available"]!.GetValue<bool>());
        Assert.True(statusB["raw_fallback"]!.GetValue<bool>());
        Assert.Equal(datasetB, statusB["dataset"]!.GetValue<string>());
        Assert.Equal(hashB, statusB["manifest_hash"]!.GetValue<string>());
        Assert.Equal(1, statusB["workflow_count"]!.GetValue<int>());

        FixedCatalogFault staleA = Assert.Throws<FixedCatalogFault>(() => reader.Detail(datasetA, "org/repo", "wf-a"));
        Assert.Equal("dataset_not_found", staleA.Code);
        Assert.Equal(404, staleA.Status);

        JsonObject detailB = reader.Detail(datasetB, "org/repo", "wf-b");
        Assert.True(detailB["projection_missing"]!.GetValue<bool>());
        Assert.True(detailB["raw_fallback"]!.GetValue<bool>());

        JsonObject docB = reader.Document(datasetB, "org/repo", "wf-b", "d", 1, hexB);
        Assert.Equal(bytesB, Convert.FromBase64String(docB["content_base64"]!.GetValue<string>()));
    }

    private static JsonObject CreateWorkflow(
        string commit,
        string repo,
        string id,
        string path,
        string? status,
        string? kind,
        string? skill,
        JsonObject documents)
    {
        return new JsonObject
        {
            ["id"] = id,
            ["title"] = $"Title {id}",
            ["goal"] = $"Goal {id}",
            ["workflow_kind"] = kind,
            ["owner_skill"] = skill,
            ["status"] = status,
            ["source"] = new JsonObject
            {
                ["repo"] = repo,
                ["commit"] = commit,
                ["path"] = path
            },
            ["steps"] = new JsonObject(),
            ["documents"] = documents,
            ["work_items"] = new JsonArray(),
            ["referenced_work_items"] = new JsonArray(),
            ["evidence"] = new JsonArray(),
            ["handoffs"] = new JsonArray(),
            ["next_action"] = null
        };
    }

    private static JsonObject CreateDoc(string id, string name, string sourcePath, bool binaryRef, int revision, string hash)
    {
        return new JsonObject
        {
            ["id"] = id,
            ["name"] = name,
            ["source_path"] = sourcePath,
            ["binary_reference"] = binaryRef,
            ["revisions"] = new JsonArray
            {
                new JsonObject
                {
                    ["revision"] = revision,
                    ["hash"] = hash,
                    ["created_at"] = null
                }
            }
        };
    }

    private static string WriteBlob(string rootDir, string dataset, byte[] bytes)
    {
        string hex = Sha256Hex(bytes);
        string blobsDir = Path.Combine(rootDir, "datasets", dataset, "blobs");
        Directory.CreateDirectory(blobsDir);
        File.WriteAllBytes(Path.Combine(blobsDir, hex), bytes);
        return hex;
    }

    private static string WriteDataset(string rootDir, string dataset, JsonObject catalog)
    {
        string datasetDir = Path.Combine(rootDir, "datasets", dataset);
        Directory.CreateDirectory(datasetDir);
        byte[] bytes = Encoding.UTF8.GetBytes(catalog.ToJsonString(new JsonSerializerOptions { WriteIndented = false }));
        File.WriteAllBytes(Path.Combine(datasetDir, "catalog.json"), bytes);
        return "sha256:" + Sha256Hex(bytes);
    }

    private static void ActivateDataset(string rootDir, string dataset, string manifestHash)
    {
        JsonObject active = new()
        {
            ["dataset"] = dataset,
            ["manifest_hash"] = manifestHash
        };
        File.WriteAllText(Path.Combine(rootDir, "active.json"), active.ToJsonString());
    }

    private static string Sha256Hex(byte[] bytes)
    {
        return Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();
    }
}
