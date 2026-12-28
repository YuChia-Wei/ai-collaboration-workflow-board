using System.Text.Json.Nodes;

namespace WorkflowCollaboration.Tests;

internal static class CollaborationExamples
{
    private static readonly JsonArray Examples = JsonNode.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "Fixtures", "examples.json")))!.AsArray();

    internal static IEnumerable<object[]> RequestCases => Examples
        .Where(v => (string?)v!["schema"] is "command" or "query")
        .Select(v => new object[] { (string)v!["id"]!, (string)v["schema"]! });

    internal static JsonObject GivenPublishedRequest(string id) =>
        Examples.Single(v => (string?)v!["id"] == id)!["value"]!.DeepClone().AsObject();
}
