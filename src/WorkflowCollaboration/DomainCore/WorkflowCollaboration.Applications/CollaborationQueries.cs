using System.Text;
using System.Text.Json.Nodes;
using WorkflowCollaboration.Domains;

namespace WorkflowCollaboration.Applications;

public static class CollaborationQueries
{
    private static readonly string[] Sections = ["tasks", "decisions", "handoffs"];
    private const string Placeholder = "00000000000000000000000000000000";
    private const string Profile = "workflow-board/collaboration/2";

    public static JsonObject Execute(JsonObject request, IReadOnlyList<JsonObject> states,
        IReadOnlySet<string> capabilities, Func<JsonObject, string> saveCursor, Func<string, JsonObject?> readCursor)
    {
        var name = (string)request["query"]!;
        var payload = request["payload"]!.AsObject();
        var reference = payload["workflow_ref"];
        var cursor = (string?)payload["cursor"] is { } key
            ? readCursor(key) ?? throw new CollaborationFault("snapshot_expired", "conflict") : null;
        if (name == "capabilities") return Capabilities(payload, capabilities);
        if (name == "workflow.find") return Find(states, payload, cursor, saveCursor);
        if (cursor is not null && (!JsonNode.DeepEquals(cursor["ref"], reference) ||
            (string?)cursor["section"] != (string?)payload["section"]))
            throw new CollaborationFault("invalid_cursor", "forbidden");
        var at = cursor?["revision"] ?? payload["at_revision"];
        var state = states.SingleOrDefault() ?? throw new CollaborationFault("workflow_not_found", "not_found");
        if (at is not null && !JsonNode.DeepEquals(state["revision"], at)) throw new CollaborationFault("snapshot_expired", "conflict");
        var result = new JsonObject { ["workflow_ref"] = reference!.DeepClone() };
        switch (name)
        {
            case "task.read":
                var task = state["tasks"]![(string)payload["task_id"]!];
                if (task is null || !JsonNode.DeepEquals(task["definition_revision"], payload["definition_revision"]))
                    throw new CollaborationFault("revision_not_found","not_found");
                result["snapshot_revision"] = state["revision"]!.DeepClone();
                result["summary"] = Task(state, task.AsObject());
                result["definition"] = task["definition"]!.DeepClone();
                result["result"] = task["result"]?.DeepClone();
                break;
            case "decision.read":
                var decision = state["decisions"]![(string)payload["decision_id"]!];
                if (decision is null || !JsonNode.DeepEquals(decision["revision"], payload["decision_revision"]))
                    throw new CollaborationFault("revision_not_found","not_found");
                result["snapshot_revision"] = state["revision"]!.DeepClone();
                result["decision"] = Decision(decision.AsObject());
                result["resolution"] = decision["resolution"]?.DeepClone();
                result["options"] = decision["options"]!.DeepClone();
                break;
            case "workflow.context":
                return Context(state, (int)payload["limit"]!, saveCursor);
            case "context.page":
                var section = (string)payload["section"]!;
                var start = (int)cursor!["start"]!;
                var limit = (int)cursor["limit"]!;
                result["revision"] = state["revision"]!.DeepClone();
                result["section"] = section;
                FillPage(result, "page", Collection(state,section), start, limit, offset => SavePage(section, state, offset, limit, saveCursor));
                break;
            default: throw new CollaborationFault("unsupported_query","unsupported");
        }
        return Bounded(result);
    }

    private static JsonObject Capabilities(JsonObject scope, IReadOnlySet<string> capabilities)
    {
        var commands = new JsonArray();
        void Add(string capability, params string[] names)
        {
            if (capabilities.Contains(capability)) foreach (var name in names) commands.Add(name);
        }
        Add("plan","workflow.create","plan.revise","document.append","task.unblock","decision.open","handoff.record","checkpoint.append");
        Add("manage","workflow.start","workflow.pause","workflow.resume","workflow.cancel","workflow.complete","task.cancel");
        Add("execute","task.claim","task.progress","task.complete");
        if (capabilities.Contains("execute") || capabilities.Contains("manage")) { commands.Add("task.release"); commands.Add("task.block"); }
        Add("decide","decision.resolve");
        return new JsonObject
        {
            ["service_contract_version"] = Profile, ["schema_version"] = "2.0", ["store_id"] = "local",
            ["namespace"] = "personal", ["project_id"] = scope["project_id"]!.DeepClone(), ["commands"] = commands,
            ["queries"] = new JsonArray("capabilities","workflow.find","workflow.context","context.page","task.read","decision.read","document.read","operation.get"),
            ["contract_status"] = "implemented", ["limits"] = new JsonObject
            {
                ["request_utf8_bytes"] = 300000, ["document_utf8_bytes"] = 256000, ["record_utf8_bytes"] = 64000,
                ["context_utf8_bytes"] = 64000, ["tasks_per_workflow"] = 100, ["decisions_per_workflow"] = 100,
                ["context_page_items"] = 20, ["header_utf8_bytes"] = 16000
            }
        };
    }

    private static JsonObject Find(IReadOnlyList<JsonObject> states, JsonObject query, JsonObject? cursor, Func<JsonObject,string> saveCursor)
    {
        var text = (string)query["q"]!;
        var limit = (int)query["limit"]!;
        var filtered = states.Where(w => ((string)w["title"]!).Contains(text, StringComparison.OrdinalIgnoreCase))
            .OrderBy(w => (string?)w["workflow_ref"]!["workflow_id"], StringComparer.Ordinal)
            .Select(w => Fields(w,"workflow_ref","title","status","revision")).ToArray();
        var baseline = CollaborationWire.Digest(string.Join('\n', filtered.Select(CollaborationWire.Canonical)));
        var start = 0;
        if (cursor is not null)
        {
            if (!JsonNode.DeepEquals(query["project_id"], cursor["project_id"]) || (string?)cursor["q"] != text ||
                (int?)cursor["limit"] != limit) throw new CollaborationFault("invalid_cursor","forbidden");
            if ((string?)cursor["baseline"] != baseline) throw new CollaborationFault("snapshot_expired","conflict");
            start = (int)cursor["start"]!;
        }
        var result = new JsonObject();
        var count = Math.Min(limit, filtered.Length - start);
        while (count > 0)
        {
            result["items"] = new JsonArray(filtered.Skip(start).Take(count).Select(w => w.DeepClone()).ToArray());
            result["has_more"] = start + count < filtered.Length;
            result["cursor"] = start + count < filtered.Length ? Placeholder : null;
            if (Bytes(result) <= 64000) break;
            count--;
        }
        if (count == 0 && start < filtered.Length) throw new CollaborationFault("limit_exceeded","limit_exceeded");
        if (count == 0) return new JsonObject { ["items"] = new JsonArray(), ["has_more"] = false, ["cursor"] = null };
        if ((bool)result["has_more"]!) result["cursor"] = saveCursor(new JsonObject
        {
            ["project_id"] = query["project_id"]!.DeepClone(), ["q"] = text, ["limit"] = limit,
            ["baseline"] = baseline, ["start"] = start + count
        });
        return result;
    }

    private static JsonObject Context(JsonObject state, int limit, Func<JsonObject,string> saveCursor)
    {
        var header = CollaborationWorkflow.Header(state);
        if (Bytes(header) > 16000) throw new CollaborationFault("limit_exceeded","limit_exceeded");
        var result = Fields(state,"workflow_ref","revision");
        result["service_contract_version"] = Profile;
        result["schema_version"] = "2.0";
        result["workflow"] = header;
        result["missing"] = Missing(state);
        var lists = Sections.ToDictionary(section => section, section => Collection(state,section));
        foreach (var section in Sections) result[section] = Page(lists[section],0,Math.Min(1,lists[section].Length));
        Bounded(result);
        foreach (var section in Sections)
            FillPage(result, section, lists[section], 0, limit, offset => SavePage(section,state,offset,limit,saveCursor));
        return Bounded(result);
    }

    private static string SavePage(string section, JsonObject state, int offset, int limit, Func<JsonObject,string> saveCursor) =>
        saveCursor(new JsonObject { ["ref"] = state["workflow_ref"]!.DeepClone(), ["revision"] = state["revision"]!.DeepClone(),
            ["section"] = section, ["start"] = offset, ["limit"] = limit });

    private static JsonObject[] Collection(JsonObject state, string section) => section switch
    {
        "tasks" => state["tasks"]!.AsObject().Select(p => Task(state,p.Value!.AsObject())).ToArray(),
        "decisions" => state["decisions"]!.AsObject().Select(p => Decision(p.Value!.AsObject())).ToArray(),
        "handoffs" => state["facts"]!["handoffs"]!.AsArray().OfType<JsonObject>().ToArray(),
        _ => throw new CollaborationFault("invalid_cursor", "forbidden")
    };

    private static void FillPage(JsonObject result, string property, JsonObject[] items, int start, int limit, Func<int,string> saveCursor)
    {
        var count = Math.Min(limit, items.Length - start);
        while (count >= 0)
        {
            var page = Page(items,start,count);
            result[property] = page;
            if (Bytes(result) <= 64000 && (count > 0 || start == items.Length))
            {
                if ((bool)page["has_more"]!) page["cursor"] = saveCursor(start + count);
                return;
            }
            count--;
        }
        throw new CollaborationFault("limit_exceeded","limit_exceeded");
    }

    private static JsonObject Page(JsonObject[] items, int start, int count) => new()
    {
        ["items"] = new JsonArray(items.Skip(start).Take(count).Select(i => i.DeepClone()).ToArray()), ["total"] = items.Length,
        ["has_more"] = start + count < items.Length, ["cursor"] = start + count < items.Length ? Placeholder : null
    };

    private static JsonObject Fields(JsonObject source, params string[] keys)
    {
        var result = new JsonObject();
        foreach (var key in keys) result[key] = source[key]?.DeepClone();
        return result;
    }

    private static JsonObject Decision(JsonObject d) => Fields(d, "id","revision","question","status","required_decider","blocks","basis");

    private static JsonObject Task(JsonObject workflow, JsonObject task)
    {
        var result = Fields(task,"id","status","definition_revision","assignment");
        var definition = task["definition"]!;
        foreach (var key in new[] { "title","dependencies","plan_basis" }) result[key] = definition[key]!.DeepClone();
        var ready = CollaborationWorkflow.Ready(workflow,task);
        result["ready"] = ready;
        result["claimable"] = ready && (string?)workflow["status"] == "active";
        var blocking = new JsonArray();
        foreach (var (_, d) in workflow["decisions"]!.AsObject())
            if ((string?)d!["status"] == "pending" && (d["blocks"]!["task_ids"]!.AsArray().Any(id => JsonNode.DeepEquals(id,task["id"])) ||
                definition["decision_ids"]!.AsArray().Any(id => JsonNode.DeepEquals(id,d["id"])))) blocking.Add(d["id"]!.DeepClone());
        if (blocking.Count > 32) throw new CollaborationFault("limit_exceeded","limit_exceeded");
        result["blocking_decision_ids"] = blocking;
        return result;
    }

    private static JsonArray Missing(JsonObject state)
    {
        var result = new JsonArray();
        var known = state["facts"]!["documents"]!.AsArray().Select(d => CollaborationWire.Canonical(d!["ref"])).ToHashSet();
        var seen = new HashSet<string>();
        void Check(JsonNode? reference, bool external = false)
        {
            if (reference is null) return;
            var key = CollaborationWire.Canonical(reference);
            var available = external ? (string?)reference["availability"] == "available" && reference["observed_at"] is not null : known.Contains(key);
            if (available || !seen.Add(key)) return;
            result.Add(new JsonObject { ["kind"] = external ? "external" : "document", ["ref"] = external ? (string?)reference["original"] : key,
                ["reason"] = external ? "availability_unknown_or_unavailable" : "revision_not_found" });
        }
        Check(state["plan"]);
        foreach (var r in state["external_work_refs"]!.AsArray()) Check(r,true);
        foreach (var (_, t) in state["tasks"]!.AsObject())
        {
            var definition = t!["definition"]!;
            Check(definition["plan_basis"]);
            foreach (var input in definition["inputs"]!.AsArray()) Check(input!["ref"],(string?)input["kind"] != "document");
        }
        foreach (var (_, d) in state["decisions"]!.AsObject()) foreach (var r in d!["basis"]!.AsArray()) Check(r);
        foreach (var r in state["completion_requirements"]!.AsArray()) foreach (var doc in r!["document_refs"]!.AsArray()) Check(doc);
        if (result.Count > 100) throw new CollaborationFault("limit_exceeded","limit_exceeded");
        return result;
    }

    private static int Bytes(JsonNode value) => Encoding.UTF8.GetByteCount(CollaborationWire.Canonical(value));
    private static JsonObject Bounded(JsonObject value) => Bytes(value) <= 64000 ? value : throw new CollaborationFault("limit_exceeded","limit_exceeded");
}
