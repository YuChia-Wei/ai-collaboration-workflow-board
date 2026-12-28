using System.Globalization;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Json.Schema;

namespace WorkflowCollaboration.Domains;

public sealed class CollaborationFault(string code, string category = "invalid", JsonObject? details = null) : Exception(code)
{
    public string Code { get; } = code;
    public string Category { get; } = category;
    public JsonObject Details { get; } = details ?? [];
}

public static class CollaborationWire
{
    private static readonly UTF8Encoding Utf8 = new(false, true);
    private static readonly Lazy<JsonSchema> Commands = new(() => Schema("command"));
    private static readonly Lazy<JsonSchema> Queries = new(() => Schema("query"));
    private static readonly System.Threading.Lock EvaluationLock = new();

    public static JsonNode? Parse(string raw)
    {
        try
        {
            if (Utf8.GetByteCount(raw) > 300_000) throw new CollaborationFault("limit_exceeded", "limit_exceeded");
            using var doc = JsonDocument.Parse(raw, new JsonDocumentOptions { AllowDuplicateProperties = false });
            ValidateScalarTree(doc.RootElement);
            return JsonNode.Parse(raw);
        }
        catch (Exception e) when (e is JsonException or InvalidOperationException or EncoderFallbackException)
        {
            throw new CollaborationFault("invalid_json");
        }
    }

    private static void ValidateScalarTree(JsonElement value)
    {
        switch (value.ValueKind)
        {
            case JsonValueKind.Object:
                foreach (var property in value.EnumerateObject()) { _ = property.Name; ValidateScalarTree(property.Value); }
                break;
            case JsonValueKind.Array:
                foreach (var item in value.EnumerateArray()) ValidateScalarTree(item);
                break;
            case JsonValueKind.String:
                _ = value.GetString();
                break;
            case JsonValueKind.Number:
                CheckInteger(value.GetRawText());
                break;
        }
    }

    private static void CheckInteger(string token)
    {
        if (token == "-0" || !long.TryParse(token, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out var integer)
            || integer is < -9007199254740991L or > 9007199254740991L)
            throw new CollaborationFault("invalid_json");
    }

    public static void Validate(JsonObject request, string definition)
    {
        var schema = definition switch { "command" => Commands.Value, "query" => Queries.Value, _ => throw new ArgumentOutOfRangeException(nameof(definition)) };
        var instance = JsonSerializer.SerializeToElement(request);
        lock (EvaluationLock)
        {
            if (!schema.Evaluate(instance, new EvaluationOptions { RequireFormatValidation = true }).IsValid)
                throw new CollaborationFault("invalid_command");
        }
    }

    private static JsonSchema Schema(string definition)
    {
        using var stream = typeof(CollaborationWire).Assembly.GetManifestResourceStream("CollaborationSchema.json")
            ?? throw new InvalidOperationException("Collaboration contract is missing");
        var schema = JsonNode.Parse(stream)!.AsObject();
        schema["$ref"] = "#/$defs/" + definition;
        schema["$id"] = "urn:workflow-board:collaboration:2:" + definition;
        return JsonSchema.Build(JsonSerializer.SerializeToElement(schema), new BuildOptions { SchemaRegistry = new() });
    }

    public static string Digest(string input) => "sha256:" + Convert.ToHexStringLower(SHA256.HashData(Utf8.GetBytes(input)));

    public static string Canonical(JsonNode? value)
    {
        var text = new StringBuilder();
        Write(value, text);
        return text.ToString();
    }

    private static void Write(JsonNode? value, StringBuilder text)
    {
        if (value is JsonObject obj)
        {
            text.Append('{');
            var first = true;
            foreach (var (key, item) in obj.OrderBy(pair => pair.Key, StringComparer.Ordinal))
            {
                if (!first) text.Append(',');
                first = false;
                Quoted(key, text);
                text.Append(':');
                Write(item, text);
            }
            text.Append('}');
        }
        else if (value is JsonArray list)
        {
            text.Append('[');
            for (var i = 0; i < list.Count; i++)
            {
                if (i > 0) text.Append(',');
                Write(list[i], text);
            }
            text.Append(']');
        }
        else if (value?.GetValueKind() == JsonValueKind.String) Quoted((string)value!, text);
        else
        {
            var scalar = value?.ToJsonString() ?? "null";
            if (value?.GetValueKind() == JsonValueKind.Number) CheckInteger(scalar);
            text.Append(scalar);
        }
    }

    private static void Quoted(string value, StringBuilder text)
    {
        _ = Utf8.GetByteCount(value);
        text.Append('"');
        foreach (var ch in value)
        {
            switch (ch)
            {
                case '"': text.Append("\\\""); break;
                case '\\': text.Append("\\\\"); break;
                case '\b': text.Append("\\b"); break;
                case '\f': text.Append("\\f"); break;
                case '\n': text.Append("\\n"); break;
                case '\r': text.Append("\\r"); break;
                case '\t': text.Append("\\t"); break;
                default:
                    if (ch < 32) text.Append("\\u").Append(((ushort)ch).ToString("x4", CultureInfo.InvariantCulture));
                    else text.Append(ch);
                    break;
            }
        }
        text.Append('"');
    }
}
