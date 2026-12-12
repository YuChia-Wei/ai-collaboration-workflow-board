using System.Text.Json.Nodes;
using WorkRecords.Domains;

namespace WorkRecords.Applications;

public sealed record RecordScope(Guid ProductId, bool Human, string Namespace, string Owner = "local-owner")
{
    public string Profile => Human ? "human" : "local";
}

public interface IWorkRecords
{
    JsonObject Execute(RecordScope scope, JsonObject command, string principal, IReadOnlyList<string> roles);
    JsonObject? Receipt(RecordScope scope, string operation);
    JsonObject? Get(RecordScope scope, string workflow);
    JsonObject? Document(RecordScope scope, string workflow, string document, int revision);
    JsonObject Context(RecordScope scope, string workflow);
    JsonArray List(RecordScope scope);
    JsonArray Events(RecordScope scope, long after);
    byte[]? Blob(RecordScope scope, string hash);
    JsonObject Export(RecordScope scope);
    JsonObject Restore(RecordScope scope, JsonObject package, bool explicitWriteBinding);
}
