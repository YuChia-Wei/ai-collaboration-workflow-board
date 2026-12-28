using System.Text.Json.Nodes;

namespace WorkflowCollaboration.Applications;

public interface ICollaborationStore
{
    JsonObject Command(JsonObject request, CollaborationAccess access);
    JsonObject Query(JsonObject request, CollaborationAccess access);
    JsonObject Overview(Guid productId);
    JsonObject Plan(Guid productId, string workflowId, string operationId, JsonObject request, CollaborationAccess access);
}

public sealed record CollaborationAccess(string Owner, JsonObject Actor, IReadOnlySet<string> Capabilities)
{
    public static CollaborationAccess Local(string actor, bool planner) => new(actor, new JsonObject
    {
        ["subject_id"] = actor, ["kind"] = "agent", ["binding_id"] = "local-board"
    }, new HashSet<string>(planner ? ["read", "plan", "execute", "manage", "decide", "change_scope"] : ["read"]));
}
