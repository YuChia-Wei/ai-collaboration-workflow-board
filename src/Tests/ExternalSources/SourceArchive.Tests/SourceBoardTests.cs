using System.Text;
using System.Text.Json.Nodes;
using SourceArchive.Domains;
using Xunit;

namespace SourceArchive.Tests;

public sealed class SourceBoardTests
{
    [Fact]
    public void Imported_tasks_keep_nested_results_and_only_ambiguous_files_are_skipped()
    {
        var (source, expected) = GivenNativeAndArchivedTasks();

        var board = WhenReadingTaskCards(source, limit: 50);

        ThenOnlyUnambiguousTaskResultsAreShown(board, expected);
    }

    private static (Archive, JsonObject) GivenNativeAndArchivedTasks()
    {
        var path = Path.Combine(AppContext.BaseDirectory, "contract", "task-projection.json");
        var fixture = JsonNode.Parse(File.ReadAllText(path))!.AsObject();
        var files = fixture["files"]!.AsObject().ToDictionary(
            file => file.Key, file => Encoding.UTF8.GetBytes((string)file.Value!));
        return (new Archive(new JsonObject(), files), fixture);
    }

    private static void ThenOnlyUnambiguousTaskResultsAreShown(JsonObject board, JsonObject expected)
    {
        var cards = board["tasks"]!.AsArray().ToDictionary(
            task => (string)task!["id"]!, task => (string)task!["result_summary"]!);
        Assert.Equal(expected["summaries"]!.AsObject().Count, cards.Count);
        foreach (var entry in expected["summaries"]!.AsObject())
            Assert.Equal((string)entry.Value!, cards[entry.Key]);
        Assert.False((bool)board["projection_complete"]!);
        var issue = Assert.Single(board["issues"]!.AsArray());
        Assert.Equal("malformed_json", (string)issue!["code"]!);
        Assert.Equal((string)expected["rejected_path"]!, (string)issue["path"]!);
    }

    [Fact]
    public void Root_arrays_require_a_task_file_but_explicit_declarations_work_elsewhere()
    {
        var source = GivenTaskListsAlongsideReportsAndLogs();

        var board = WhenReadingTaskCards(source, limit: 50);

        ThenOnlyDeclaredTasksAndTaskFilesCount(board);
    }

    [Fact]
    public void Diagnostic_heavy_board_preserves_identity_and_makes_progress_when_a_single_card_exceeds_the_page()
    {
        var (source, identity) = GivenOversizedCardBeforeAnotherTask();

        var first = WhenReadingTaskCards(source, limit: 1);
        ThenTruncatedCardKeepsItsIdentityAndDiagnostics(first, identity);

        var second = WhenReadingTaskCards(source, limit: 1, offset: 1);
        ThenNextPageContainsTheLastTask(second);
    }

    [Fact]
    public void Project_CanonicalTasksTakePrecedenceOverInlineAndManifestFallback()
    {
        var source = GivenConflictingTaskFileWorkflowAndManifest();

        var board = WhenReadingTaskCards(source, limit: 20);

        ThenTaskFileWinsAndUnmatchedManifestEntriesRemain(board);
    }

    [Fact]
    public void Project_DuplicateCanonicalTaskIdsSetProjectionIncompleteAndRecordDiagnostic()
    {
        var source = GivenTwoTaskFilesWithTheSameId();

        var board = WhenReadingTaskCards(source, limit: 10);

        ThenFirstDefinitionSurvivesAndDuplicateIsReported(board);
    }

    [Fact]
    public void Project_ReportsMalformedYamlAndStillResolvesAliasesInValidFrontmatter()
    {
        var source = GivenMalformedYamlAndAValidMarkdownTask();

        var board = WhenReadingTaskCards(source, limit: 10);

        ThenBrokenFileIsReportedAndValidAliasesAreResolved(board);
    }

    [Fact]
    public void Project_YamlCoreSchemaPreservesOffNoYesAndBlocksAliasBomb()
    {
        var source = GivenLiteralYamlWordsAndExcessiveAliases();

        var board = WhenReadingTaskCards(source, limit: 10);

        ThenLiteralWordsRemainTextAndExcessiveAliasesAreRejected(board);
    }

    [Fact]
    public void Project_EnforcesDisplayFieldDependenciesFileSizeAndDiagnosticsBounds()
    {
        var source = GivenLargeTaskWithOversizedLinkedAndMalformedFiles();

        var board = WhenReadingTaskCards(source, limit: 50);

        ThenDiagnosticsAreBoundedWithoutLosingTheIssueCount(board);
        ThenDisplayFieldsAndDependenciesAreTruncated(board);
    }

    [Fact]
    public void Project_RejectsInvalidOffsetAndLimitWithReplicaFault()
    {
        var source = GivenEmptyArchive();

        var negativeOffset = WhenRequestingPage(source, offset: -1, limit: 10);
        ThenPageIsRejected(negativeOffset);

        var zeroLimit = WhenRequestingPage(source, offset: 0, limit: 0);
        ThenPageIsRejected(zeroLimit);

        var overLimit = WhenRequestingPage(source, offset: 0, limit: 51);
        ThenPageIsRejected(overLimit);
    }

    [Fact]
    public void Project_PaginatesUnderResponseByteBudget()
    {
        var source = GivenFortyCardsWithLargeDescriptions();

        var page = WhenReadingTaskCards(source, limit: 50);

        ThenPartialPageFitsTheResponseBudget(page);
    }

    private sealed record Archive(JsonObject Manifest, Dictionary<string, byte[]> Files);

    private static Archive GivenTaskListsAlongsideReportsAndLogs()
    {
        var files = new Dictionary<string, byte[]>
        {
            ["evidence/log.json"] = """[{"message":"read"}, {"id":"event","title":"Logged"}]"""u8.ToArray(),
            ["report.yaml"] = "- id: result\n  title: Measured\n"u8.ToArray(),
            ["tasks/items.json"] = """[{"id":"json-task"}]"""u8.ToArray(),
            ["tasks/items.yml"] = "- id: yaml-task\n"u8.ToArray(),
            ["workflow.yaml"] = "tasks:\n  - id: inline-task\n"u8.ToArray(),
            ["declared.json"] = """{"task_id":"declared-task","title":"Explicit"}"""u8.ToArray()
        };
        return new(new JsonObject(), files);
    }

    private static (Archive Source, string Identity) GivenOversizedCardBeforeAnotherTask()
    {
        // A control character occupies six canonical JSON bytes. Each field individually fits.
        var text = new string('\u0001', 4_000);
        var dependencies = new JsonArray();
        for (int i = 0; i < 50; i++) dependencies.Add(text[..200]);
        var map = new JsonObject
        {
            [text] = new JsonObject
            {
                ["id"] = text,
                ["status"] = text,
                ["title"] = text,
                ["description"] = text,
                ["owner_skill"] = text,
                ["result_summary"] = text,
                ["deferred_reason"] = text,
                ["dependencies"] = dependencies
            },
            ["last"] = new JsonObject { ["id"] = "last", ["title"] = "Next" }
        };
        var files = new Dictionary<string, byte[]>
        {
            ["tasks/map.json"] =
            Encoding.UTF8.GetBytes(new JsonObject { ["tasks"] = map }.ToJsonString())
        };
        for (int i = 0; i < 32; i++) files[$"tasks/{i}-{new string('x', 950)}.json"] = "{"u8.ToArray();
        return (new Archive(new JsonObject(), files), text);
    }

    private static Archive GivenConflictingTaskFileWorkflowAndManifest()
    {
        var manifest = JsonNode.Parse("""
            {
              "source": { "id": "src-1" },
              "workflow": {
                "id": "WF-1",
                "tasks": [
                  { "id": "T-1", "title": "Inline summary", "status": "todo" },
                  { "id": "T-2", "title": "Manifest only", "status": "deferred" }
                ],
                "steps": [
                  { "id": "S-1", "title": "Workflow step", "status": "custom-status" }
                ]
              },
              "files": [
                { "path": "tasks/t1.md", "mode": "100644", "size": 52, "sha256": "sha256:0000000000000000000000000000000000000000000000000000000000000000" },
                { "path": "workflow.yaml", "mode": "100644", "size": 61, "sha256": "sha256:0000000000000000000000000000000000000000000000000000000000000000" }
              ]
            }
            """)!.AsObject();

        var mdBytes = Encoding.UTF8.GetBytes("---\nid: T-1\ntitle: Canonical T1\nstatus: done\n---\nBody\n");
        var wfBytes = Encoding.UTF8.GetBytes("tasks:\n  T-1:\n    title: Workflow T1\n    status: blocked\n");
        manifest["files"]![0]!["size"] = mdBytes.Length;
        manifest["files"]![1]!["size"] = wfBytes.Length;

        var files = new Dictionary<string, byte[]>
        {
            ["tasks/t1.md"] = mdBytes,
            ["workflow.yaml"] = wfBytes
        };
        return new(manifest, files);
    }

    private static Archive GivenTwoTaskFilesWithTheSameId()
    {
        var t1 = Encoding.UTF8.GetBytes("""{"metadata":{"id":"DUP-1","title":"First","status":"done"}}""");
        var t2 = Encoding.UTF8.GetBytes("id: DUP-1\ntitle: Second\nstatus: off\n");
        var manifest = new JsonObject
        {
            ["files"] = new JsonArray
            {
                new JsonObject { ["path"] = "tasks/a.json", ["mode"] = "100644", ["size"] = t1.Length, ["sha256"] = ReplicaHash.Bytes(t1) },
                new JsonObject { ["path"] = "tasks/b.yaml", ["mode"] = "100644", ["size"] = t2.Length, ["sha256"] = ReplicaHash.Bytes(t2) }
            }
        };

        var files = new Dictionary<string, byte[]>
        {
            ["tasks/a.json"] = t1,
            ["tasks/b.yaml"] = t2
        };
        return new(manifest, files);
    }

    private static Archive GivenMalformedYamlAndAValidMarkdownTask()
    {
        var files = new Dictionary<string, byte[]>
        {
            ["tasks/broken.yaml"] = "id: T-1\ntitle: [unfinished\n"u8.ToArray(),
            ["tasks/valid.md"] = """
                ---
                id: T-2
                title: &label Verify release
                description: *label
                ---
                Body text
                """u8.ToArray()
        };
        return new(new JsonObject(), files);
    }

    private static Archive GivenLiteralYamlWordsAndExcessiveAliases()
    {
        var goodYaml = Encoding.UTF8.GetBytes("id: no\ntitle: yes\nstatus: off\n");
        var aliasBomb = Encoding.UTF8.GetBytes("""
            a: &a ["x", "x", "x", "x", "x", "x", "x", "x", "x", "x"]
            b: &b [*a, *a, *a, *a, *a, *a, *a, *a, *a, *a]
            c: &c [*b, *b, *b, *b, *b, *b, *b, *b, *b, *b]
            d: &d [*c, *c, *c, *c, *c, *c, *c, *c, *c, *c]
            e: &e [*d, *d, *d, *d, *d, *d, *d, *d, *d, *d]
            """);

        var manifest = new JsonObject
        {
            ["files"] = new JsonArray
            {
                new JsonObject { ["path"] = "tasks/good.yaml", ["mode"] = "100644", ["size"] = goodYaml.Length, ["sha256"] = ReplicaHash.Bytes(goodYaml) },
                new JsonObject { ["path"] = "tasks/bomb.yaml", ["mode"] = "100644", ["size"] = aliasBomb.Length, ["sha256"] = ReplicaHash.Bytes(aliasBomb) }
            }
        };

        var files = new Dictionary<string, byte[]>
        {
            ["tasks/good.yaml"] = goodYaml,
            ["tasks/bomb.yaml"] = aliasBomb
        };
        return new(manifest, files);
    }

    private static Archive GivenLargeTaskWithOversizedLinkedAndMalformedFiles()
    {
        var longText = new string('x', 4_500);
        var deps = new JsonArray();
        for (var i = 0; i < 60; i++)
        {
            deps.Add($"dep-{i}-" + new string('y', 220));
        }

        var boundedTaskJson = new JsonObject
        {
            ["id"] = "T-BOUND",
            ["title"] = longText,
            ["description"] = longText,
            ["dependencies"] = deps
        };
        var boundedBytes = Encoding.UTF8.GetBytes(boundedTaskJson.ToJsonString());
        var oversizedBytes = new byte[1_048_576 + 1];
        Array.Fill(oversizedBytes, (byte)'a');

        var manifestFiles = new JsonArray
        {
            new JsonObject { ["path"] = "tasks/bounded.json", ["mode"] = "100644", ["size"] = boundedBytes.Length, ["sha256"] = ReplicaHash.Bytes(boundedBytes) },
            new JsonObject { ["path"] = "tasks/oversized.json", ["mode"] = "100644", ["size"] = oversizedBytes.Length, ["sha256"] = ReplicaHash.Bytes(oversizedBytes) },
            new JsonObject { ["path"] = "tasks/symlink.md", ["mode"] = "120777", ["size"] = 5, ["sha256"] = ReplicaHash.Bytes(Encoding.UTF8.GetBytes("other")) }
        };

        var files = new Dictionary<string, byte[]>
        {
            ["tasks/bounded.json"] = boundedBytes,
            ["tasks/oversized.json"] = oversizedBytes,
            ["tasks/symlink.md"] = Encoding.UTF8.GetBytes("other")
        };

        for (var i = 0; i < 60; i++)
        {
            var badPath = $"tasks/bad-{i:D2}.json";
            var badBytes = Encoding.UTF8.GetBytes("{bad");
            manifestFiles.Add(new JsonObject { ["path"] = badPath, ["mode"] = "100644", ["size"] = badBytes.Length, ["sha256"] = ReplicaHash.Bytes(badBytes) });
            files[badPath] = badBytes;
        }

        var manifest = new JsonObject { ["files"] = manifestFiles };
        return new(manifest, files);
    }

    private static Archive GivenEmptyArchive()
    {
        var manifest = new JsonObject { ["files"] = new JsonArray() };
        var files = new Dictionary<string, byte[]>();
        return new(manifest, files);
    }

    private static Archive GivenFortyCardsWithLargeDescriptions()
    {
        var manifestFiles = new JsonArray();
        var files = new Dictionary<string, byte[]>();
        var bigField = new string('z', 4_000);

        for (var i = 0; i < 40; i++)
        {
            var path = $"tasks/item-{i:D2}.json";
            var json = new JsonObject
            {
                ["id"] = $"ITEM-{i:D2}",
                ["title"] = bigField,
                ["description"] = bigField,
                ["result"] = bigField
            };
            var bytes = Encoding.UTF8.GetBytes(json.ToJsonString());
            manifestFiles.Add(new JsonObject { ["path"] = path, ["mode"] = "100644", ["size"] = bytes.Length, ["sha256"] = ReplicaHash.Bytes(bytes) });
            files[path] = bytes;
        }

        var manifest = new JsonObject { ["files"] = manifestFiles };
        return new(manifest, files);
    }

    private static JsonObject WhenReadingTaskCards(Archive source, int limit, int offset = 0) =>
        SourceBoard.Project(source.Manifest, source.Files, offset, limit);

    private static Exception? WhenRequestingPage(Archive source, int offset, int limit) =>
        Record.Exception(() => WhenReadingTaskCards(source, limit, offset));

    private static void ThenPageIsRejected(Exception? error) => Assert.Equal(400, Assert.IsType<ReplicaFault>(error).Status);

    private static void ThenOnlyDeclaredTasksAndTaskFilesCount(JsonObject board)
    {
        Assert.True((bool)board["projection_complete"]!);
        Assert.Equal(4, (int)board["total"]!);
        Assert.Equal(new[] { "declared-task", "inline-task", "json-task", "yaml-task" },
            board["tasks"]!.AsArray().Select(t => (string)t!["id"]!).Order(StringComparer.Ordinal));
    }

    private static void ThenTruncatedCardKeepsItsIdentityAndDiagnostics(JsonObject first, string text)
    {
        // ASCII and escaped controls have the same byte width regardless of property order.
        Assert.InRange(Encoding.UTF8.GetByteCount(first.ToJsonString()), 1, 260_000);
        Assert.False((bool)first["projection_complete"]!);
        Assert.Equal(32, (int)first["issue_count"]!);
        Assert.True((bool)first["has_more"]!);
        var task = Assert.Single(first["tasks"]!.AsArray())!;
        Assert.Equal(text, (string?)task["id"]);
        Assert.Equal(text, (string?)task["status"]);
        Assert.True((bool)task["details_truncated"]!);
    }

    private static void ThenNextPageContainsTheLastTask(JsonObject second)
    {
        Assert.Equal("last", (string?)Assert.Single(second["tasks"]!.AsArray())!["id"]);
        Assert.False((bool)second["has_more"]!);
    }

    private static void ThenTaskFileWinsAndUnmatchedManifestEntriesRemain(JsonObject result)
    {
        Assert.Equal("source-board/1", result["projection_version"]!.GetValue<string>());
        Assert.True(result["projection_complete"]!.GetValue<bool>());
        Assert.Equal(0, result["issue_count"]!.GetValue<int>());
        Assert.Equal(3, result["total"]!.GetValue<int>());

        var tasks = result["tasks"]!.AsArray();
        Assert.Equal(3, tasks.Count);
        Assert.Equal("T-1", tasks[0]!["id"]!.GetValue<string>());
        Assert.Equal("Canonical T1", tasks[0]!["title"]!.GetValue<string>());
        Assert.Equal("done", tasks[0]!["status"]!.GetValue<string>());
        Assert.Equal("tasks/t1.md", tasks[0]!["source_path"]!.GetValue<string>());
        Assert.Equal("frontmatter", tasks[0]!["source_selector"]!.GetValue<string>());
        Assert.Equal("explicit_id", tasks[0]!["identity_basis"]!.GetValue<string>());

        Assert.Equal("T-2", tasks[1]!["id"]!.GetValue<string>());
        Assert.Equal("deferred", tasks[1]!["status"]!.GetValue<string>());
        Assert.Null(tasks[1]!["source_path"]);

        Assert.Equal("S-1", tasks[2]!["id"]!.GetValue<string>());
        Assert.Equal("custom-status", tasks[2]!["status"]!.GetValue<string>());
    }

    private static void ThenFirstDefinitionSurvivesAndDuplicateIsReported(JsonObject result)
    {
        Assert.False(result["projection_complete"]!.GetValue<bool>());
        Assert.Equal(1, result["issue_count"]!.GetValue<int>());
        Assert.Equal(1, result["total"]!.GetValue<int>());
        var tasks = result["tasks"]!.AsArray();
        Assert.Equal("First", tasks[0]!["title"]!.GetValue<string>());
        Assert.Equal("duplicate_task_id", result["issues"]!.AsArray()[0]!["code"]!.GetValue<string>());
    }

    private static void ThenBrokenFileIsReportedAndValidAliasesAreResolved(JsonObject board)
    {
        Assert.False((bool)board["projection_complete"]!);
        Assert.Equal(1, (int)board["issue_count"]!);
        var issue = Assert.Single(board["issues"]!.AsArray())!;
        Assert.Equal("malformed_yaml", (string)issue["code"]!);
        Assert.Equal("tasks/broken.yaml", (string)issue["path"]!);

        var card = Assert.Single(board["tasks"]!.AsArray())!;
        Assert.Equal("T-2", (string)card["id"]!);
        Assert.Equal("Verify release", (string)card["title"]!);
        Assert.Equal("Verify release", (string)card["description"]!);
    }

    private static void ThenLiteralWordsRemainTextAndExcessiveAliasesAreRejected(JsonObject result)
    {
        Assert.False(result["projection_complete"]!.GetValue<bool>());
        Assert.Equal(1, result["issue_count"]!.GetValue<int>());
        Assert.Equal(1, result["total"]!.GetValue<int>());
        var card = result["tasks"]!.AsArray()[0]!;
        Assert.Equal("no", card["id"]!.GetValue<string>());
        Assert.Equal("yes", card["title"]!.GetValue<string>());
        Assert.Equal("off", card["status"]!.GetValue<string>());
    }

    // Independent limits from BC-Contracts/SourceReplica/README.md (replica.board).
    private static void ThenDiagnosticsAreBoundedWithoutLosingTheIssueCount(JsonObject result)
    {
        Assert.False(result["projection_complete"]!.GetValue<bool>());
        Assert.Equal(62, result["issue_count"]!.GetValue<int>());
        var diags = result["issues"]!.AsArray();
        Assert.True(diags.Count <= 50);
        Assert.True(Encoding.UTF8.GetByteCount(ReplicaHash.Canonical(diags)) <= 32_768);
    }

    private static void ThenDisplayFieldsAndDependenciesAreTruncated(JsonObject result)
    {
        var card = result["tasks"]!.AsArray()[0]!;
        Assert.True(card["details_truncated"]!.GetValue<bool>());
        Assert.Equal(4_000, card["title"]!.GetValue<string>().Length);
        Assert.Equal(4_000, card["description"]!.GetValue<string>().Length);
        var projectedDeps = card["dependencies"]!.AsArray();
        Assert.Equal(50, projectedDeps.Count);
        Assert.Equal(200, projectedDeps[0]!.GetValue<string>().Length);
    }

    private static void ThenPartialPageFitsTheResponseBudget(JsonObject page1)
    {
        Assert.Equal(40, page1["total"]!.GetValue<int>());
        Assert.True(page1["has_more"]!.GetValue<bool>());
        var page1Tasks = page1["tasks"]!.AsArray();
        Assert.True(page1Tasks.Count < 40);
        Assert.True(page1Tasks.Count >= 1);
        Assert.True(Encoding.UTF8.GetByteCount(ReplicaHash.Canonical(page1)) <= 260_000);
    }
}
