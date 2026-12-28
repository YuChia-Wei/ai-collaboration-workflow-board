using System;
using System.Collections.Generic;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using SourceArchive.Files;
using Xunit;

namespace SourceArchive.Tests;

public sealed partial class FixedCatalogTests
{
    private sealed record VerifiedDocument(FixedSourceCatalog Reader, string Dataset, string Digest);

    private VerifiedDocument GivenVerifiedDocument()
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
        return new VerifiedDocument(reader, dataset, docHex);
    }

    private FixedSourceCatalog GivenCatalogOf201WorkflowsIncludingTwentyWithoutStatus()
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
        return new FixedSourceCatalog(_rootDir);
    }

    private sealed record InstallationCatalog(FixedSourceCatalog Reader, string Dataset, string TextHash, string BinaryHash,
        string MissingHash, string ExternalHash, byte[] Text, byte[] Binary);

    private InstallationCatalog GivenInstallationAndMinimalWorkflowsWithOriginalDocuments()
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
        return new InstallationCatalog(reader, dataset, docAHex, docBHex, missingBlobHex, binaryRefHex,
            exactUtf8Bytes, nonUtf8Bytes);
    }

    private (FixedSourceCatalog Reader, string Dataset) GivenCompetingNextActions()
    {
        string dataset = new('7', 40);
        JsonObject workflows = new();
        string hash = WriteBlob(_rootDir, dataset, "source"u8.ToArray());
        JsonObject Case(string id, string status)
        {
            var step = new JsonObject
            {
                ["task_id"] = "T1",
                ["status"] = status,
                ["next_step"] = "Run checks",
                ["source_path"] = "tasks/T1.json",
                ["source_document_id"] = "t1"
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
        return (reader, dataset);
    }

    private sealed record PinnedCatalog(FixedSourceCatalog Reader, string First, string Second, string Hash, string Blob, byte[] Bytes);

    private PinnedCatalog GivenTwoDatasetsWithOnlyTheFirstPinned()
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
        return new PinnedCatalog(reader, datasetA, datasetB, hashB, hexB, bytesB);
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
