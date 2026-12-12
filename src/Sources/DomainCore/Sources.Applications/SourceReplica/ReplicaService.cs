using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using SourceReplica.Domains;
using static SourceReplica.Applications.ReplicaProtocol;

namespace SourceReplica.Applications;

public sealed class ReplicaService
{
    private readonly ISourceReplica _store;

    public ReplicaService(ISourceReplica store)
    {
        _store = store;
    }

    public JsonNode Command(JsonElement envelope, ReplicaAccess access)
    {
        var document = Read(envelope, access);
        var command = ParseCommandEnvelope(document);
        if (!access.CanPlan) throw new ReplicaFault("plan_required", 403);
        var digest = ReplicaHash.Digest(new JsonObject
        {
            ["purpose"] = ContractVersion,
            ["authority"] = new JsonObject { ["owner_id"] = access.Owner, ["actor"] = access.Actor.DeepClone() },
            ["command"] = document
        });
        return _store.ExecuteCommand(command, digest, access.Owner);
    }

    public JsonNode Query(JsonElement envelope, ReplicaAccess access)
    {
        var query = ParseQueryEnvelope(Read(envelope, access));
        return _store.ExecuteQuery(query, access.Owner, access.CanPlan);
    }

    private static JsonObject Read(JsonElement envelope, ReplicaAccess access)
    {
        if (!access.CanRead || string.IsNullOrWhiteSpace(access.Owner) || access.Actor["binding_id"] is null)
        {
            throw new ReplicaFault("unauthorized", 401);
        }

        if (envelope.ValueKind != JsonValueKind.Object)
        {
            throw new ReplicaFault("invalid_envelope", 400);
        }

        var envelopeNode = ReadObject(envelope);
        var canonicalEnvelope = ReplicaHash.Canonical(envelopeNode);
        if (Encoding.UTF8.GetByteCount(canonicalEnvelope) > MaxRequestBytes)
        {
            throw new ReplicaFault("request_too_large", 413);
        }
        return envelopeNode;
    }
}
