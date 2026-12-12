using System.Text.Json;
using System.Text.Json.Nodes;

namespace SourceReplica.Applications;

public sealed record ReplicaAccess(string Owner, JsonObject Actor, bool CanRead, bool CanPlan);

public interface ISourceReplica : Sources.Applications.ISourceRepository
{
    JsonNode Execute(JsonElement envelope, bool writing, ReplicaAccess access);
}
