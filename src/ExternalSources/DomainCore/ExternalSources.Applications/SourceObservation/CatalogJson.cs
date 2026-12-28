using System.Text.Json;

namespace SourceObservation.Applications;

// HTTP, MCP and stored observations must agree on field names, required values and duplicate keys.
public static class CatalogJson
{
    public static JsonSerializerOptions Options { get; } = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
        RespectRequiredConstructorParameters = true,
        RespectNullableAnnotations = true,
        AllowDuplicateProperties = false
    };
}
