using System.Text.Json.Nodes;

namespace WorkflowCollaboration.Domains;

public sealed record CollaborationChange(JsonObject State, JsonObject Facts, JsonArray Effects);

public sealed partial class CollaborationWorkflow
{
    private const long MaxSafeInteger = 9_007_199_254_740_991L;
    private static readonly string[] FactKeys =
    [
        "documents",
        "task_definitions",
        "decision_revisions",
        "assignments",
        "evidence",
        "handoffs",
        "checkpoints"
    ];

    private readonly JsonObject _actor, _command, _payload, _facts;
    private readonly HashSet<string> _capabilities;
    private readonly string _time, _commandName;
    private readonly long _beforeRevision;
    private readonly Func<string,string> _nextId;
    private JsonObject _workflow;
    private readonly Dictionary<string,JsonObject> _documentRefs = new(StringComparer.Ordinal);
    private readonly Dictionary<string,JsonObject> _evidence = new(StringComparer.Ordinal);
    private readonly JsonArray _effects = new();
    private readonly JsonArray _freshDocuments = new();
    private readonly JsonArray _freshTaskDefinitions = new();
    private readonly JsonArray _freshDecisionRevisions = new();
    private readonly JsonArray _freshAssignments = new();
    private readonly JsonArray _freshEvidence = new();
    private readonly JsonArray _freshHandoffs = new();
    private readonly JsonArray _freshCheckpoints = new();

    private CollaborationWorkflow(JsonObject? state, JsonObject command, JsonObject actor, IReadOnlySet<string> capabilities,
        string time, Func<string,string> nextId)
    {
        _nextId = nextId;
        _actor = CloneObj(actor);
        _command = command;
        _payload = Obj(command, "payload") ?? throw new CollaborationFault("invalid_command");
        _capabilities = new HashSet<string>(capabilities, StringComparer.Ordinal);
        _time = time;
        _beforeRevision = state is null ? 0 : GetInt64(state["revision"]);
        _commandName = Str(command, "command") ?? "";
        _workflow = state is null ? new JsonObject() : CloneObj(state);

        AuthorizeCollaborationCommand(_capabilities, _commandName);

        if (_commandName == "workflow.create")
        {
            Demand(state is null, "workflow_exists", "conflict");
        }
        else
        {
            Demand(state is not null, "workflow_not_found", "not_found");
        }

        Demand(
            TryGetInt64(_command["expected_revision"], out var expectedRevision) && expectedRevision == _beforeRevision,
            "revision_conflict",
            "conflict",
            new JsonObject { ["current_revision"] = _beforeRevision });

        _facts = new JsonObject
        {
            ["documents"] = _freshDocuments,
            ["task_definitions"] = _freshTaskDefinitions,
            ["decision_revisions"] = _freshDecisionRevisions,
            ["assignments"] = _freshAssignments,
            ["evidence"] = _freshEvidence,
            ["handoffs"] = _freshHandoffs,
            ["checkpoints"] = _freshCheckpoints
        };

        if (state is not null)
        {
            if (Obj(_workflow, "document_heads") is JsonObject existingHeads)
            {
                foreach (var kv in existingHeads)
                {
                    if (kv.Value is JsonObject headObj && Obj(headObj, "ref") is JsonObject headRef)
                    {
                        _documentRefs[DocKey(headRef)] = CloneObj(headRef);
                    }
                }
            }

            if (Obj(_workflow, "facts") is JsonObject priorFacts)
            {
                if (Arr(priorFacts, "documents") is JsonArray priorDocuments)
                {
                    foreach (var docNode in priorDocuments)
                    {
                        if (docNode is JsonObject docObj && Obj(docObj, "ref") is JsonObject docRef)
                        {
                            _documentRefs[DocKey(docRef)] = CloneObj(docRef);
                        }
                    }
                }

                if (Arr(priorFacts, "evidence") is JsonArray priorEvidence)
                {
                    foreach (var evNode in priorEvidence)
                    {
                        if (evNode is JsonObject evObj && Str(evObj, "id") is string evId)
                        {
                            _evidence[evId] = CloneObj(evObj);
                        }
                    }
                }
            }
        }
        if (_commandName == "workflow.create")
        {
            _workflow = new JsonObject
            {
                ["workflow_ref"] = Clone(_command["workflow_ref"]),
                ["title"] = Clone(_payload["title"]),
                ["goal"] = Clone(_payload["goal"]),
                ["scope"] = Clone(_payload["scope"]),
                ["skill"] = Clone(_payload["skill"]),
                ["external_work_refs"] = Clone(_payload["external_work_refs"]),
                ["status"] = "draft",
                ["revision"] = 0L,
                ["plan"] = null,
                ["tasks"] = new JsonObject(),
                ["decisions"] = new JsonObject(),
                ["document_heads"] = new JsonObject(),
                ["completion_requirements"] = new JsonArray(),
                ["requirement_dispositions"] = new JsonArray(),
                ["latest_handoff_id"] = null,
                ["created_at"] = _time,
                ["updated_at"] = _time,
                ["result"] = null
            };
        }
        else
        {
            Demand(Equal(_workflow["workflow_ref"], _command["workflow_ref"]), "workflow_ref_mismatch", "forbidden");
            if (IsTerminal(Str(_workflow, "status")))
            {
                Demand(
                    _commandName is "checkpoint.append" or "handoff.record" or "document.append",
                    "terminal_workflow",
                    "conflict");
            }
        }
    }

    public static CollaborationChange Apply(JsonObject? state, JsonObject command, JsonObject actor, IReadOnlySet<string> capabilities,
        string time, Func<string,string>? nextId = null)
    {
        var workflow = new CollaborationWorkflow(state, command, actor, capabilities, time, nextId ?? (kind => kind + "_" + Guid.NewGuid().ToString("N")));
        return workflow.Execute();
    }

    private CollaborationChange Execute()
    {
        switch (_commandName)
        {
            case "workflow.create": break;
            case "plan.revise": RevisePlan(); break;
            case "document.append": AppendSupportingDocument(); break;
            case "workflow.start": Start(); break;
            case "workflow.pause": Pause(); break;
            case "workflow.resume": Resume(); break;
            case "workflow.cancel": Cancel(); break;
            case "workflow.complete": Complete(); break;
            case "task.claim": ClaimTask(); break;
            case "decision.open": OpenDecision(); break;
            case "decision.resolve": ResolveDecision(); break;
            case "handoff.record": RecordHandoff(); break;
            case "checkpoint.append": AppendCheckpoint(); break;
            case "task.progress" or "task.release" or "task.block" or "task.unblock" or "task.complete" or "task.cancel":
                UpdateTask(); break;
            default: throw new CollaborationFault("unsupported_command", "unsupported");
        }
        var finalTasks = Obj(_workflow, "tasks")!;
        var finalDecisions = Obj(_workflow, "decisions")!;
        ValidateDag(finalTasks);
        Demand(finalTasks.Count <= 100 && finalDecisions.Count <= 100, "limit_exceeded", "limit_exceeded");

        foreach (var kv in finalTasks)
        {
            var t = (JsonObject)kv.Value!;
            Demand((Str(t, "status") == "in_progress") == (t["assignment"] is not null), "invalid_assignment_state");
            Demand(Size(t) <= 64_000, "limit_exceeded", "limit_exceeded");
            // Both the decision and the task definition can introduce a new blocker.
            if (_commandName is "decision.open" or "plan.revise") BlockingDecisionIds(_workflow, t);
        }

        foreach (var kv in finalDecisions)
        {
            Demand(Size(kv.Value) <= 64_000, "limit_exceeded", "limit_exceeded");
        }

        foreach (var kv in _facts)
        {
            if (kv.Key != "documents" && kv.Value is JsonArray items)
            {
                foreach (var item in items)
                {
                    Demand(Size(item) <= 64_000, "limit_exceeded", "limit_exceeded");
                }
            }
        }

        Demand(Size(Header(_workflow)) <= 16_000, "limit_exceeded", "limit_exceeded");

        var nextRev = Increment(_beforeRevision);
        _workflow["revision"] = nextRev;
        _workflow["updated_at"] = _time;
        AddEffect("workflow", Str(Obj(_workflow, "workflow_ref")!, "workflow_id")!, nextRev);
        var history = Obj(_workflow, "facts") ?? new JsonObject();
        foreach (var key in FactKeys)
        {
            if (history[key] is not JsonArray entries) history[key] = entries = new JsonArray();
            foreach (var item in _facts[key]!.AsArray()) entries.Add(Clone(item));
        }
        if (_workflow["facts"] is null) _workflow["facts"] = history;
        return new CollaborationChange(_workflow, _facts, _effects);
    }
}
