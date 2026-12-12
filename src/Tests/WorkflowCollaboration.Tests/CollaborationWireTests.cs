using System.Text.Json.Nodes;
using WorkflowCollaboration.Domains;

namespace WorkflowCollaboration.Tests;

public sealed class CollaborationWireTests
{
    private static readonly JsonNode Vectors = JsonNode.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory,"Fixtures","vectors.json")))!;
    private static readonly JsonArray Examples = JsonNode.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory,"Fixtures","examples.json")))!.AsArray();
    public static IEnumerable<object[]> CanonicalCases => Vectors["valid"]!.AsArray().Select(v => new object[] { (string)v!["json"]!, (string)v["canonical"]!, (string)v["digest"]! });
    public static IEnumerable<object[]> InvalidCases => Vectors["invalid"]!.AsArray().Select(v => new object[] { (string)v!["json"]! });
    public static IEnumerable<object[]> RequestCases => Examples.Where(v => (string?)v!["schema"] is "command" or "query")
        .Select(v => new object[] { (string)v!["id"]!, (string)v["schema"]! });

    [Theory, MemberData(nameof(CanonicalCases))]
    public void CanonicalEncodingAndDigestMatchIndependentWireVectors(string raw, string canonical, string digest)
    {
        Assert.Equal(canonical, CollaborationWire.Canonical(CollaborationWire.Parse(raw)));
        Assert.Equal(digest, CollaborationWire.Digest(canonical));
    }

    [Theory, MemberData(nameof(InvalidCases))]
    public void MalformedMessagesCannotBeDigestedAsAcceptedInput(string raw) =>
        Assert.Equal("invalid_json", Assert.Throws<CollaborationFault>(() => CollaborationWire.Parse(raw)).Code);

    [Theory, MemberData(nameof(RequestCases))]
    public void PublishedRequestShapeIsAcceptedAndClientSuppliedActorRejected(string id, string schema)
    {
        var request = Example(id);
        CollaborationWire.Validate(request,schema);
        request["actor"] = new JsonObject { ["kind"] = "human" };
        Assert.Equal("invalid_command", Assert.Throws<CollaborationFault>(() => CollaborationWire.Validate(request,schema)).Code);
    }

    internal static JsonObject Example(string id) =>
        Examples.Single(v => (string?)v!["id"] == id)!["value"]!.DeepClone().AsObject();
}
