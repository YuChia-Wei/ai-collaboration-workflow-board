using System.Text.Json;
using System.Text.Json.Serialization;
using ProductBacklog.Domains;

namespace ProductBacklog.Applications;

// The HTTP contract and stored cards both carry a single GUID for the optional assignment.
public sealed class SprintIdJsonConverter : JsonConverter<SprintId>
{
    public override SprintId Read(ref Utf8JsonReader reader, Type type, JsonSerializerOptions options) =>
        new(reader.GetGuid());

    public override void Write(Utf8JsonWriter writer, SprintId value, JsonSerializerOptions options) =>
        writer.WriteStringValue(value.Value);
}
