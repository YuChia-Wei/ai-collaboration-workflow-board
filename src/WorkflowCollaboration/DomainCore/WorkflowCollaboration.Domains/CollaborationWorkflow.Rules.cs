using System.Globalization;
using System.Text;
using System.Text.Json.Nodes;

namespace WorkflowCollaboration.Domains;

public sealed partial class CollaborationWorkflow
{
    public static JsonObject Header(JsonObject state)
    {
        return new JsonObject
        {
            ["title"] = Clone(state["title"]),
            ["goal"] = Clone(state["goal"]),
            ["scope"] = Clone(state["scope"]),
            ["status"] = Clone(state["status"]),
            ["plan"] = Clone(state["plan"]),
            ["skill"] = Clone(state["skill"]),
            ["external_work_refs"] = Clone(state["external_work_refs"]),
            ["completion_requirements"] = Clone(state["completion_requirements"]),
            ["requirement_dispositions"] = Clone(state["requirement_dispositions"]),
            ["result"] = Clone(state["result"])
        };
    }

    public static bool Ready(JsonObject state, JsonObject task)
    {
        if (Str(task, "status") != "pending" || task["assignment"] is not null)
        {
            return false;
        }

        var definition = Obj(task, "definition");
        if (definition?["plan_basis"] is null)
        {
            return false;
        }

        var tasks = Obj(state, "tasks");
        var dependencies = Arr(definition, "dependencies");
        if (dependencies is not null)
        {
            foreach (var depNode in dependencies)
            {
                var depId = StrVal(depNode);
                if (depId is null ||
                    tasks is null ||
                    !tasks.TryGetPropertyValue(depId, out var depTaskNode) ||
                    depTaskNode is not JsonObject depTask ||
                    Str(depTask, "status") != "completed")
                {
                    return false;
                }
            }
        }

        var inputs = Arr(definition, "inputs");
        if (inputs is not null)
        {
            foreach (var inputNode in inputs)
            {
                if (inputNode is not JsonObject input)
                {
                    return false;
                }

                if (Str(input, "kind") == "document")
                {
                    continue;
                }

                var inputRef = Obj(input, "ref");
                if (inputRef is null ||
                    Str(inputRef, "availability") != "available" ||
                    inputRef["observed_at"] is null)
                {
                    return false;
                }
            }
        }

        var decisions = Obj(state, "decisions");
        if (decisions is not null)
        {
            foreach (var kv in decisions)
            {
                if (kv.Value is JsonObject decision && BlocksTask(decision, task))
                {
                    return false;
                }
            }
        }

        return true;
    }

    private static void Demand(bool condition, string code, string category = "invalid", JsonObject? details = null)
    {
        if (!condition)
        {
            throw new CollaborationFault(code, category, details);
        }
    }

    private static bool IsTerminal(string? status) => status is "completed" or "cancelled";

    private static bool Equal(JsonNode? a, JsonNode? b) =>
        string.Equals(CollaborationWire.Canonical(a), CollaborationWire.Canonical(b), StringComparison.Ordinal);

    private static int Size(JsonNode? value) =>
        Encoding.UTF8.GetByteCount(CollaborationWire.Canonical(value));

    private static long Increment(long value)
    {
        Demand(value >= -MaxSafeInteger && value < MaxSafeInteger, "limit_exceeded", "limit_exceeded");
        return value + 1;
    }

    private static void RequireCapability(IReadOnlySet<string> capabilities, string name) =>
        Demand(capabilities.Contains(name), "forbidden", "forbidden");

    private static string CommandCapability(string command)
    {
        if (command.StartsWith("workflow.", StringComparison.Ordinal))
        {
            return command == "workflow.create" ? "plan" : "manage";
        }

        if (command == "plan.revise")
        {
            return "plan";
        }

        if (command == "task.cancel")
        {
            return "manage";
        }

        if (command == "task.unblock")
        {
            return "plan";
        }

        if (command.StartsWith("task.", StringComparison.Ordinal))
        {
            return "execute";
        }

        if (command == "decision.resolve")
        {
            return "decide";
        }

        return "plan";
    }

    private static void AuthorizeCollaborationCommand(IReadOnlySet<string> capabilities, string command)
    {
        if (command is "task.release" or "task.block" && capabilities.Contains("manage"))
        {
            return;
        }

        RequireCapability(capabilities, CommandCapability(command));
    }

    private static bool CanDecide(JsonObject actor, IReadOnlySet<string> capabilities, JsonObject decision)
    {
        if (!capabilities.Contains("decide"))
        {
            return false;
        }

        var requiredDecider = Obj(decision, "required_decider")!;
        if (Str(requiredDecider, "kind") == "human")
        {
            return Str(actor, "kind") == "human";
        }

        return string.Equals(Str(actor, "subject_id"), Str(requiredDecider, "subject_id"), StringComparison.Ordinal);
    }

    private static string DocKey(JsonObject docRef) =>
        string.Concat(Str(docRef, "document_id"), "@", GetInt64(docRef["revision"]).ToString(CultureInfo.InvariantCulture));

    private static List<JsonObject> TaskDocs(JsonObject definition)
    {
        var docs = new List<JsonObject>();
        if (Obj(definition, "plan_basis") is { } basis) docs.Add(basis);
        foreach (var inputNode in Arr(definition, "inputs")!)
        {
            var input = (JsonObject)inputNode!;
            if (Str(input, "kind") == "document")
            {
                docs.Add(Obj(input, "ref")!);
            }
        }

        return docs;
    }

    private static bool IdsUnique(IReadOnlyCollection<string> values)
    {
        var seen = new HashSet<string>(StringComparer.Ordinal);
        foreach (var value in values)
        {
            if (!seen.Add(value))
            {
                return false;
            }
        }

        return true;
    }

    private static bool IsPendingDecision(JsonObject decision) => Str(decision, "status") == "pending";

    public static JsonArray BlockingDecisionIds(JsonObject state, JsonObject task)
    {
        var result = new JsonArray();
        foreach (var (_, value) in state["decisions"]!.AsObject())
        {
            var decision = value!.AsObject();
            if (!BlocksTask(decision, task)) continue;
            Demand(result.Count < 32, "limit_exceeded", "limit_exceeded");
            result.Add(Clone(decision["id"]));
        }
        return result;
    }

    private static bool BlocksTask(JsonObject decision, JsonObject task)
    {
        if (!IsPendingDecision(decision))
        {
            return false;
        }

        var taskId = Str(task, "id");
        var decisionId = Str(decision, "id");
        var blocks = Obj(decision, "blocks");
        if (blocks is not null && Arr(blocks, "task_ids") is JsonArray blockedTaskIds && taskId is not null && ContainsString(blockedTaskIds, taskId))
        {
            return true;
        }

        var definition = Obj(task, "definition");
        if (definition is not null && Arr(definition, "decision_ids") is JsonArray taskDecisionIds && decisionId is not null && ContainsString(taskDecisionIds, decisionId))
        {
            return true;
        }

        return false;
    }

    private static void ValidateDag(JsonObject tasks)
    {
        var done = new HashSet<string>(StringComparer.Ordinal);
        var visiting = new HashSet<string>(StringComparer.Ordinal);

        void Visit(string id)
        {
            Demand(tasks.TryGetPropertyValue(id, out var taskNode) && taskNode is JsonObject, "invalid_dependency");
            if (done.Contains(id))
            {
                return;
            }

            Demand(!visiting.Contains(id), "dependency_cycle");
            visiting.Add(id);
            var taskObj = (JsonObject)taskNode!;
            foreach (var depNode in Arr(Obj(taskObj, "definition")!, "dependencies")!)
            {
                var dependency = StrVal(depNode)!;
                Demand(!string.Equals(dependency, id, StringComparison.Ordinal), "invalid_dependency");
                Visit(dependency);
            }

            visiting.Remove(id);
            done.Add(id);
        }

        foreach (var kv in tasks)
        {
            Visit(kv.Key);
        }
    }

    private static JsonNode? Clone(JsonNode? node) => node?.DeepClone();

    private static JsonObject CloneObj(JsonObject obj) => (JsonObject)obj.DeepClone();

    private static string? Str(JsonObject obj, string key) =>
        obj.TryGetPropertyValue(key, out var node) ? StrVal(node) : null;

    private static string? StrVal(JsonNode? node) =>
        node is JsonValue jv && jv.TryGetValue<string>(out var value) ? value : null;

    private static JsonObject? Obj(JsonObject obj, string key) =>
        obj.TryGetPropertyValue(key, out var node) ? node as JsonObject : null;

    private static JsonArray? Arr(JsonObject obj, string key) =>
        obj.TryGetPropertyValue(key, out var node) ? node as JsonArray : null;

    private static bool Bool(JsonObject obj, string key) =>
        obj.TryGetPropertyValue(key, out var node) &&
        node is JsonValue jv &&
        jv.TryGetValue<bool>(out var value) &&
        value;

    private static bool TryGetInt64(JsonNode? node, out long result) =>
        long.TryParse(node?.ToJsonString(), NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out result);

        private static long GetInt64(JsonNode? node)
    {
        Demand(TryGetInt64(node, out var value), "limit_exceeded", "limit_exceeded");
        return value;
    }

    private static bool IsTruthy(JsonNode? node)
    {
        if (node is null)
        {
            return false;
        }

        if (node is JsonValue jv)
        {
            if (jv.TryGetValue<bool>(out var b))
            {
                return b;
            }

            if (jv.TryGetValue<string>(out var s))
            {
                return !string.IsNullOrEmpty(s);
            }

            if (jv.TryGetValue<double>(out var d))
            {
                return d != 0.0 && !double.IsNaN(d);
            }

            if (jv.TryGetValue<long>(out var l))
            {
                return l != 0L;
            }

            if (jv.TryGetValue<decimal>(out var m))
            {
                return m != 0m;
            }
        }

        return true;
    }

    private static bool ContainsString(JsonArray array, string target)
    {
        foreach (var node in array)
        {
            if (string.Equals(StrVal(node), target, StringComparison.Ordinal))
            {
                return true;
            }
        }

        return false;
    }

    private static HashSet<string> ToStringSet(JsonArray array)
    {
        var set = new HashSet<string>(StringComparer.Ordinal);
        foreach (var node in array)
        {
            if (StrVal(node) is string value)
            {
                set.Add(value);
            }
        }

        return set;
    }
}
