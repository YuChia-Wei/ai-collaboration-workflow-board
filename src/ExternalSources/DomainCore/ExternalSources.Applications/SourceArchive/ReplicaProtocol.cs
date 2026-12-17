using System.Text.Json;
using System.Text.Json.Nodes;
using SourceArchive.Domains;

namespace SourceArchive.Applications;

public static class ReplicaProtocol
{
    public const string ContractVersion = "workflow-board/source-replica/1";
    private const string SchemaVersion = "1.0";
    public const string ExpectedNamespace = "personal";
    public const int MaxRequestBytes = 300_000;
    public const long MaxSafeInteger = 9_007_199_254_740_991L;
    private const int MaxIdLength = 160;
    private const int MaxJsonDepth = 64;

    public sealed record ProjectRef(string StoreId, string Namespace, string ProjectId);

    public sealed record CommandEnvelope(
        ProjectRef ProjectRef,
        string Command,
        JsonObject Payload,
        string OperationId,
        long ExpectedRevision);

    public sealed record QueryEnvelope(
        ProjectRef ProjectRef,
        string Query,
        JsonObject Payload);

    public static JsonObject ReadObject(JsonElement value) => ConvertStrictObject(value, 0);

    private static JsonObject ConvertStrictObject(JsonElement element, int depth)
    {
        if (depth > MaxJsonDepth)
        {
            throw new ReplicaFault("invalid_json", 400);
        }

        if (element.ValueKind != JsonValueKind.Object)
        {
            throw new ReplicaFault("invalid_json", 400);
        }

        var obj = new JsonObject();
        var seen = new HashSet<string>(StringComparer.Ordinal);
        foreach (var prop in element.EnumerateObject())
        {
            if (!seen.Add(prop.Name))
            {
                throw new ReplicaFault("duplicate_key", 400);
            }

            obj[prop.Name] = ConvertStrictNode(prop.Value, depth + 1);
        }

        return obj;
    }

    private static JsonNode? ConvertStrictNode(JsonElement element, int depth)
    {
        if (depth > MaxJsonDepth)
        {
            throw new ReplicaFault("invalid_json", 400);
        }

        switch (element.ValueKind)
        {
            case JsonValueKind.Object:
                return ConvertStrictObject(element, depth);
            case JsonValueKind.Array:
            {
                var arr = new JsonArray();
                foreach (var item in element.EnumerateArray())
                {
                    arr.Add(ConvertStrictNode(item, depth + 1));
                }

                return arr;
            }
            case JsonValueKind.String:
                return JsonValue.Create(element.GetString()!);
            case JsonValueKind.True:
                return JsonValue.Create(true);
            case JsonValueKind.False:
                return JsonValue.Create(false);
            case JsonValueKind.Null:
                return null;
            case JsonValueKind.Number:
            {
                var raw = element.GetRawText();
                if (!element.TryGetInt64(out var value))
                {
                    throw new ReplicaFault("invalid_number", 400);
                }

                if (value == 0 && raw.StartsWith('-'))
                {
                    throw new ReplicaFault("invalid_number", 400);
                }

                if (value < -MaxSafeInteger || value > MaxSafeInteger)
                {
                    throw new ReplicaFault("invalid_number", 400);
                }

                return JsonValue.Create(value);
            }
            default:
                throw new ReplicaFault("invalid_json", 400);
        }
    }

    internal static CommandEnvelope ParseCommandEnvelope(JsonObject envelope)
    {
        RequireExactKeys(
            envelope,
            "service_contract_version",
            "schema_version",
            "project_ref",
            "command",
            "payload",
            "operation_id",
            "expected_revision");

        ValidateHeaderVersions(envelope);
        var projectRef = ParseProjectRef(RequireObject(envelope, "project_ref"));
        var command = RequireString(envelope, "command");
        if (command is not ("replica.begin" or "replica.chunk.put" or "replica.activate"))
        {
            throw new ReplicaFault("unknown_command", 400);
        }

        var payload = RequireObject(envelope, "payload");
        var operationId = RequireValidId(envelope, "operation_id");
        var expectedRevision = RequireInt64InRange(envelope, "expected_revision", 0, MaxSafeInteger);
        return new CommandEnvelope(projectRef, command, payload, operationId, expectedRevision);
    }

    internal static QueryEnvelope ParseQueryEnvelope(JsonObject envelope)
    {
        RequireExactKeys(
            envelope,
            "service_contract_version",
            "schema_version",
            "project_ref",
            "query",
            "payload");

        ValidateHeaderVersions(envelope);
        var projectRef = ParseProjectRef(RequireObject(envelope, "project_ref"));
        var query = RequireString(envelope, "query");
        if (query is not (
                "replica.capabilities"
                or "replica.list"
                or "replica.read"
                or "replica.manifest"
                or "replica.board"
                or "replica.file.chunk"
                or "replica.chunks.read"
                or "replica.operation.get"))
        {
            throw new ReplicaFault("unknown_query", 400);
        }

        var payload = RequireObject(envelope, "payload");
        return new QueryEnvelope(projectRef, query, payload);
    }

    private static void ValidateHeaderVersions(JsonObject envelope)
    {
        var contractVersion = RequireString(envelope, "service_contract_version");
        if (!string.Equals(contractVersion, ContractVersion, StringComparison.Ordinal))
        {
            throw new ReplicaFault("unsupported_contract_version", 400);
        }

        var schemaVersion = RequireString(envelope, "schema_version");
        if (!string.Equals(schemaVersion, SchemaVersion, StringComparison.Ordinal))
        {
            throw new ReplicaFault("unsupported_schema_version", 400);
        }
    }

    private static ProjectRef ParseProjectRef(JsonObject obj)
    {
        RequireExactKeys(obj, "store_id", "namespace", "project_id");
        var storeId = RequireValidId(obj, "store_id");
        var ns = RequireString(obj, "namespace");
        if (!string.Equals(ns, ExpectedNamespace, StringComparison.Ordinal))
        {
            throw new ReplicaFault("invalid_namespace", 400);
        }

        var projectId = RequireValidId(obj, "project_id");
        return new ProjectRef(storeId, ns, projectId);
    }

    public static void RequireExactKeys(JsonObject obj, params string[] keys)
    {
        if (obj.Count != keys.Length)
        {
            throw new ReplicaFault("invalid_schema", 400);
        }

        for (var i = 0; i < keys.Length; i++)
        {
            if (!obj.ContainsKey(keys[i]))
            {
                throw new ReplicaFault("invalid_schema", 400);
            }
        }
    }

    public static JsonObject RequireObject(JsonObject obj, string key)
    {
        if (!obj.TryGetPropertyValue(key, out var node) || node is not JsonObject child)
        {
            throw new ReplicaFault("invalid_schema", 400);
        }

        return child;
    }

    public static JsonArray RequireArray(JsonObject obj, string key)
    {
        if (!obj.TryGetPropertyValue(key, out var node) || node is not JsonArray arr)
        {
            throw new ReplicaFault("invalid_schema", 400);
        }

        return arr;
    }

    public static string RequireString(JsonObject obj, string key)
    {
        if (!obj.TryGetPropertyValue(key, out var node)
            || node is not JsonValue value
            || !value.TryGetValue<string>(out var str))
        {
            throw new ReplicaFault("invalid_schema", 400);
        }

        return str;
    }

    public static string? RequireNullableString(JsonObject obj, string key)
    {
        if (!obj.TryGetPropertyValue(key, out var node))
        {
            throw new ReplicaFault("invalid_schema", 400);
        }

        if (node is null)
        {
            return null;
        }

        if (node is not JsonValue value || !value.TryGetValue<string>(out var str))
        {
            throw new ReplicaFault("invalid_schema", 400);
        }

        return str;
    }

    public static long RequireInt64InRange(JsonObject obj, string key, long min, long max)
    {
        if (!obj.TryGetPropertyValue(key, out var node)
            || node is not JsonValue value
            || !value.TryGetValue<long>(out var number))
        {
            throw new ReplicaFault("invalid_schema", 400);
        }

        if (number < min || number > max)
        {
            throw new ReplicaFault("value_out_of_range", 400);
        }

        return number;
    }

    public static int RequireInt32InRange(JsonObject obj, string key, int min, int max)
    {
        var number = RequireInt64InRange(obj, key, min, max);
        return (int)number;
    }

    public static string RequireValidId(JsonObject obj, string key)
    {
        var id = RequireString(obj, key);
        if (!IsValidId(id))
        {
            throw new ReplicaFault("invalid_identifier", 400);
        }

        return id;
    }

    public static bool IsValidId(string value)
    {
        if (string.IsNullOrEmpty(value) || value.Length > MaxIdLength)
        {
            return false;
        }

        if (value is "constructor" or "prototype" or "__proto__")
        {
            return false;
        }

        if (!IsAsciiAlnum(value[0]))
        {
            return false;
        }

        for (var i = 1; i < value.Length; i++)
        {
            var c = value[i];
            if (!IsAsciiAlnum(c) && c != '.' && c != '_' && c != '-')
            {
                return false;
            }
        }

        return true;
    }

    public static bool IsAsciiAlnum(char c)
    {
        return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9');
    }
}
