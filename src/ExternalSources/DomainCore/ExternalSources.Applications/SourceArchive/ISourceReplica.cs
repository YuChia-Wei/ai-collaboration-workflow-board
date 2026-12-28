using System.Text.Json.Nodes;
using static SourceArchive.Applications.ReplicaProtocol;

namespace SourceArchive.Applications;

public sealed record ReplicaAccess(string Owner, JsonObject Actor, bool CanRead, bool CanPlan);

public interface ISourceReplica
{
    JsonNode ExecuteCommand(CommandEnvelope command, string digest, string owner);
    JsonNode ExecuteQuery(QueryEnvelope query, string owner, bool canPlan);
}
