using System.Text.Json;
using System.Text.Json.Nodes;
using WorkflowCollaboration.Applications;
using WorkflowCollaboration.Domains;

namespace WorkflowBoard.Desktop;

internal sealed record WorkSource(string Title, string Id, string Version, string? Repository = null)
{
    public override string ToString() => Repository is null
        ? $"本機  ·  {Title}   /   版本 {Version}  ·  {Id[..Math.Min(8, Id.Length)]}"
        : $"{Repository}  ·  {Title}   /   版本 {Version}  ·  {Id}";

    public JsonObject Selection() => Repository is null
        ? new() { ["source"] = "native", ["item_id"] = Id, ["source_version"] = Version }
        : new() { ["repository_id"] = Repository, ["issue_id"] = Id, ["source_version"] = Version };

    public static WorkSource FromLink(JsonObject link) =>
        new((string)link["title"]!, (string)(link["item_id"] ?? link["issue_id"])!,
            (string)link["source_version"]!, (string?)link["repository_id"]);
}

internal sealed record WorkflowDetail(JsonObject Header, IReadOnlyList<JsonObject> Tasks);

internal static class WorkflowOperations
{
    private const string Contract = "workflow-board/collaboration/2";
    private static CollaborationAccess Owner() => new(PendingJournal.Actor, new JsonObject
    {
        ["subject_id"] = PendingJournal.Actor, ["kind"] = "human", ["binding_id"] = "local-desktop"
    }, new HashSet<string> { "read", "plan", "execute", "manage" });

    public static FeatureCommand Links(string workflow, long revision, IReadOnlyList<WorkSource> sources,
        string? title = null, string? goal = null, bool remove = false)
    {
        var (command, description) = title is not null ? ("create", "建立工作流") :
            remove ? ("unlink", "解除需求關聯") : ("link", "加入需求關聯");
        var data = new JsonObject { ["pbis"] = new JsonArray(sources.Select(x => (JsonNode)x.Selection()).ToArray()) };
        if (title is not null)
        {
            data["title"] = title;
            data["goal"] = goal;
        }
        return new("workflow." + command, description, Pack(workflow, revision, data));
    }

    public static FeatureCommand Action(string workflow, long revision, string command, string description, JsonObject data) =>
        new("workflow." + command, description, Pack(workflow, revision, data));

    private static JsonObject Pack(string workflow, long revision, JsonObject data) => new()
    {
        ["target"] = workflow, ["revision"] = revision, ["data"] = data.DeepClone()
    };

    // A first plan contains independent tasks with one explicit completion criterion each.
    public static FeatureCommand FirstPlan(string workflow, long revision, string goal, string[] tasks, string criterion)
    {
        var text = goal + "\n\n" + string.Join("\n", tasks.Select(t => "- " + t)) + "\n\n完成條件\n" + criterion;
        var plan = new JsonObject { ["document_id"] = "plan", ["expected_document_revision"] = 0, ["content"] = text };
        var basis = new JsonObject { ["document_id"] = "plan", ["revision"] = 1, ["content_hash"] = CollaborationWire.Digest(text) };
        var changes = new JsonArray();
        var ids = new JsonArray();
        for (int i = 0; i < tasks.Length; i++)
        {
            var id = $"T{i + 1}";
            ids.Add(id);
            var definition = new JsonObject
            {
                ["id"] = id, ["title"] = tasks[i], ["description"] = tasks[i],
                ["scope"] = new JsonObject { ["included"] = goal, ["excluded"] = "" },
                ["completion_criteria"] = new JsonArray(criterion), ["dependencies"] = new JsonArray(),
                ["plan_basis"] = basis.DeepClone(), ["inputs"] = new JsonArray(),
                ["expected_artifacts"] = new JsonArray(), ["decision_ids"] = new JsonArray(), ["workstream"] = null
            };
            changes.Add(new JsonObject { ["kind"] = "add", ["definition"] = definition });
        }
        var requirement = new JsonObject
        {
            ["id"] = "R1", ["description"] = criterion, ["task_ids"] = ids, ["document_refs"] = new JsonArray()
        };
        return Action(workflow, revision, "plan.revise", "儲存工作計畫", new JsonObject
        {
            ["plan"] = plan, ["execution_impact"] = "declared", ["task_changes"] = changes,
            ["unaffected_task_ids"] = new JsonArray(), ["decision_dispositions"] = new JsonArray(),
            ["completion_requirements"] = new JsonArray(requirement), ["requirement_dispositions"] = new JsonArray()
        });
    }

    public static FeatureCommand Claim(string workflow, long revision, JsonObject task) =>
        Action(workflow, revision, "task.claim", "認領任務", new JsonObject
        {
            ["task_id"] = task["id"]!.DeepClone(), ["expected_definition_revision"] = task["definition_revision"]!.DeepClone(),
            ["session"] = null
        });

    public static FeatureCommand Progress(string workflow, long revision, JsonObject task, string summary, bool complete)
    {
        var data = new JsonObject
        {
            ["task_id"] = task["id"]!.DeepClone(),
            ["assignment"] = task["assignment"]!["ref"]!.DeepClone()
        };
        if (complete)
        {
            data["result"] = new JsonObject
            {
                ["summary"] = summary, ["evidence"] = new JsonArray(), ["artifacts"] = new JsonArray(),
                ["limitations"] = new JsonArray(),
                ["criterion_results"] = new JsonArray(new JsonObject
                {
                    ["criterion_index"] = 0, ["outcome"] = "satisfied", ["explanation"] = summary,
                    ["evidence_ids"] = new JsonArray()
                })
            };
        }
        else
        {
            data["summary"] = summary;
            data["evidence"] = new JsonArray();
        }
        return Action(workflow, revision, complete ? "task.complete" : "task.progress", complete ? "完成任務" : "更新進度", data);
    }

    private static JsonObject Reference(Guid product, string workflow) => new()
    {
        ["store_id"] = "local", ["namespace"] = "personal", ["project_id"] = product.ToString(),
        ["record_kind"] = "collaboration", ["workflow_id"] = workflow
    };

    private static JsonObject Read(ICollaborationStore store, Guid product, string workflow, string query, JsonObject payload)
    {
        payload["workflow_ref"] = Reference(product, workflow);
        return store.Query(new()
        {
            ["service_contract_version"] = Contract, ["schema_version"] = "2.0", ["query"] = query, ["payload"] = payload
        }, Owner());
    }

    public static WorkflowDetail Detail(ICollaborationStore store, Guid product, string id, long revision)
    {
        var context = Read(store, product, id, "workflow.context", new() { ["limit"] = 20 });
        if (context["revision"]!.Deserialize<long>() != revision)
            throw new CollaborationFault("snapshot_expired", "conflict");
        var tasks = new List<JsonObject>();
        var page = context["tasks"]!;
        while (true)
        {
            tasks.AddRange(page["items"]!.AsArray().OfType<JsonObject>());
            if ((string?)page["cursor"] is not { } cursor) break;
            page = Read(store, product, id, "context.page", new() { ["section"] = "tasks", ["cursor"] = cursor })["page"]!;
        }
        return new(context["workflow"]!.AsObject(), tasks);
    }

    public static JsonObject TaskDetail(ICollaborationStore store, Guid product, string id, long revision, JsonObject task) =>
        Read(store, product, id, "task.read", new()
        {
            ["task_id"] = task["id"]!.DeepClone(), ["definition_revision"] = task["definition_revision"]!.DeepClone(),
            ["at_revision"] = revision
        });

    public static RecoveryResult Execute(ICollaborationStore store, PendingChange change, string kind, JsonObject payload, bool submit)
    {
        var id = (string)payload["target"]!;
        var operation = change.OperationId.ToString();
        JsonNode result;
        if (!submit)
        {
            var response = Read(store, change.ProductId, id, "operation.get", new() { ["operation_id"] = operation });
            if (response["receipt"] is null) return new(change, null, null, null);
        }
        if (kind is "workflow.create" or "workflow.link" or "workflow.unlink")
        {
            var request = payload["data"]!.DeepClone().AsObject();
            request["type"] = kind;
            request["expectedRevision"] = payload["revision"]!.DeepClone();
            result = store.Plan(change.ProductId, id, operation, request, Owner());
        }
        else
        {
            result = store.Command(new()
            {
                ["service_contract_version"] = Contract, ["schema_version"] = "2.0",
                ["operation_id"] = operation, ["command"] = kind["workflow.".Length..],
                ["workflow_ref"] = Reference(change.ProductId, id),
                ["expected_revision"] = payload["revision"]!.DeepClone(), ["payload"] = payload["data"]!.DeepClone()
            }, Owner());
        }
        if ((string?)result["operation_id"] != operation ||
            !JsonNode.DeepEquals(result["workflow_ref"], Reference(change.ProductId, id)))
            throw new InvalidDataException("operation_target_mismatch");
        var revision = result["revision"] ?? result["current_revision"];
        return new(change, (bool?)result["accepted"], revision?.Deserialize<long>(), (string?)result["failure"]?["error"]);
    }
}
