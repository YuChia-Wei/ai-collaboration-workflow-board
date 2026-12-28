using System.Globalization;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace WorkRecords.Domains;

public sealed class WorkRecordFault : Exception
{
    public WorkRecordFault(int status, string code) : base(code) => Status = status;
    public int Status { get; }
}

public static class RecordJson
{
    public static void Require([System.Diagnostics.CodeAnalysis.DoesNotReturnIf(false)] bool valid, string code, int status = 422)
    {
        if (!valid) throw new WorkRecordFault(status, code);
    }

    public static string Text(this JsonObject o, string key, string code = "invalid_fields")
    {
        Require(o[key] is JsonValue v && v.TryGetValue<string>(out var s) && !string.IsNullOrWhiteSpace(s), code);
        return (string)o[key]!;
    }

    public static int Int(this JsonObject o, string key)
    {
        if (o[key] is JsonValue value)
        {
            if (value.TryGetValue<int>(out var i) && i >= 0) return i;
            if (value.TryGetValue<long>(out var n) && n is >= 0 and <= int.MaxValue) return (int)n;
        }
        throw new WorkRecordFault(422, "invalid_" + key);
    }

    public static string? OptionalText(this JsonObject o, string key) => o[key] is null ? null : o.Text(key);
    public static JsonObject Obj(this JsonObject o, string key) => o[key] as JsonObject ?? throw new WorkRecordFault(422, "invalid_" + key);
    public static JsonArray Arr(this JsonObject o, string key) => o[key] as JsonArray ?? throw new WorkRecordFault(422, "invalid_" + key);
    public static JsonObject Copy(this JsonObject o) => (JsonObject)o.DeepClone();
    public static void Merge(this JsonObject target, JsonObject input)
    {
        foreach (var (k,v) in input) target[k] = v?.DeepClone();
    }

    public static void Fields(this JsonObject o, params string[] allowed) =>
        Require(o.All(k => allowed.Contains(k.Key, StringComparer.Ordinal)), "invalid_fields");

    public static string[] Strings(this JsonObject o, string key, bool unique = false)
    {
        var values = o.Arr(key).Select(v => v is JsonValue j && j.TryGetValue<string>(out var s) && !string.IsNullOrWhiteSpace(s)
            ? s : throw new WorkRecordFault(422, "invalid_" + key)).ToArray();
        Require(!unique || values.Distinct(StringComparer.Ordinal).Count() == values.Length, "invalid_" + key);
        return values;
    }

    public static string Hash(byte[] value) => Convert.ToHexStringLower(SHA256.HashData(value));
    public static string Hash(JsonNode value) => Hash(Encoding.UTF8.GetBytes(Canonical(value)));

    // The portable profile uses compact Unicode JSON with object keys sorted by scalar value.
    public static string Canonical(JsonNode? node)
    {
        var result = new StringBuilder();
        Write(node, result);
        return result.ToString();
    }

    private static void Write(JsonNode? node, StringBuilder result)
    {
        switch (node)
        {
            case JsonObject obj:
                result.Append('{');
                var first = true;
                foreach (var (key, value) in obj.OrderBy(k => k.Key, ScalarComparer.Instance))
                {
                    if (!first) result.Append(',');
                    first = false;
                    Quote(key, result);
                    result.Append(':');
                    Write(value, result);
                }
                result.Append('}');
                break;
            case JsonArray arr:
                result.Append('[');
                for (var i = 0; i < arr.Count; i++)
                {
                    if (i != 0) result.Append(',');
                    Write(arr[i], result);
                }
                result.Append(']');
                break;
            case JsonValue v when v.TryGetValue<string>(out var s):
                Quote(s, result);
                break;
            default:
                result.Append(node?.ToJsonString() ?? "null");
                break;
        }
    }

    private static void Quote(string value, StringBuilder result)
    {
        result.Append('"');
        foreach (var ch in value)
        {
            switch (ch)
            {
                case '"': result.Append("\\\""); break;
                case '\\': result.Append("\\\\"); break;
                case '\b': result.Append("\\b"); break;
                case '\t': result.Append("\\t"); break;
                case '\r': result.Append("\\r"); break;
                case '\n': result.Append("\\n"); break;
                case '\f': result.Append("\\f"); break;
                case < ' ': result.Append("\\u").Append(((int)ch).ToString("x4", CultureInfo.InvariantCulture)); break;
                default: result.Append(ch); break;
            }
        }
        result.Append('"');
    }

    private sealed class ScalarComparer : IComparer<string>
    {
        public static readonly ScalarComparer Instance = new();
        public int Compare(string? x, string? y) =>
            Encoding.UTF8.GetBytes(x!).AsSpan().SequenceCompareTo(Encoding.UTF8.GetBytes(y!));
    }
}
