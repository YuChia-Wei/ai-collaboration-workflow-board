using System.Text.Json.Nodes;
using WorkflowCollaboration.Domains;

namespace WorkflowCollaboration.Tests;

public sealed class CollaborationWireTests
{
    private static readonly JsonNode Vectors = JsonNode.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "Fixtures", "vectors.json")))!;
    public static IEnumerable<object[]> CanonicalCases => Vectors["valid"]!.AsArray().Select(v => new object[] { (string)v!["json"]!, (string)v["canonical"]!, (string)v["digest"]! });
    public static IEnumerable<object[]> GivenMalformedMessages() => Vectors["invalid"]!.AsArray().Select(v => new object[] { (string)v!["json"]! });
    public static IEnumerable<object[]> RequestCases => CollaborationExamples.RequestCases;

    [Theory, MemberData(nameof(CanonicalCases))]
    public void CanonicalEncodingAndDigestMatchIndependentWireVectors(string raw, string canonical, string digest)
    {
        var request = GivenPublishedMessage(raw);

        var encoded = WhenEncodingMessage(request);
        var actualDigest = WhenDigestingCanonicalMessage(canonical);

        ThenWireRepresentationMatches(encoded, canonical, actualDigest, digest);
    }

    [Theory, MemberData(nameof(GivenMalformedMessages))]
    public void MalformedMessagesCannotBeDigestedAsAcceptedInput(string raw)
    {
        var error = WhenReadingMessage(raw);

        ThenRequestIsRejected(error, "invalid_json");
    }

    [Theory, MemberData(nameof(RequestCases))]
    public void PublishedRequestShapeIsAcceptedAndClientSuppliedActorRejected(string id, string schema)
    {
        var request = CollaborationExamples.GivenPublishedRequest(id);

        var published = WhenValidating(request, schema);
        var impersonation = WhenClientSuppliesAnActor(request, schema);

        ThenRequestIsAccepted(published);
        ThenRequestIsRejected(impersonation, "invalid_command");
    }

    [Fact]
    public void ProgressEvidenceRejectsAnImpossibleDateEvenWhenTheTimestampPatternMatches()
    {
        var report = GivenProgressWithEvidence("2024-02-29T12:00:00.000Z");

        var onLeapDay = WhenValidating(report, "command");
        var impossible = WhenChangingObservationTime(report, "2025-02-29T12:00:00.000Z");

        ThenRequestIsAccepted(onLeapDay);
        ThenRequestIsRejected(impossible, "invalid_command");
    }

    private static JsonNode? GivenPublishedMessage(string raw) => CollaborationWire.Parse(raw);

    private static string WhenEncodingMessage(JsonNode? message) => CollaborationWire.Canonical(message);

    private static string WhenDigestingCanonicalMessage(string canonical) => CollaborationWire.Digest(canonical);

    private static Exception? WhenReadingMessage(string raw) => Record.Exception(() => CollaborationWire.Parse(raw));

    private static Exception? WhenValidating(JsonObject request, string schema) =>
        Record.Exception(() => CollaborationWire.Validate(request, schema));

    private static Exception? WhenClientSuppliesAnActor(JsonObject request, string schema)
    {
        request["actor"] = new JsonObject { ["kind"] = "human" };
        return WhenValidating(request, schema);
    }

    private static JsonObject GivenProgressWithEvidence(string observedAt)
    {
        var request = CollaborationExamples.GivenPublishedRequest("C10");
        var evidence = new JsonObject
        {
            ["id"] = "E1",
            ["summary"] = "Build passed",
            ["outcome"] = "passed",
            ["observed_at"] = observedAt,
            ["artifact_refs"] = new JsonArray(),
            ["limitations"] = new JsonArray()
        };
        request["payload"]!["evidence"]!.AsArray().Add(evidence);
        return request;
    }

    private static Exception? WhenChangingObservationTime(JsonObject request, string observedAt)
    {
        var evidence = request["payload"]!["evidence"]!.AsArray();
        evidence[^1]!["observed_at"] = observedAt;
        return WhenValidating(request, "command");
    }

    private static void ThenWireRepresentationMatches(string encoded, string canonical, string actualDigest, string digest)
    {
        Assert.Equal(canonical, encoded);
        Assert.Equal(digest, actualDigest);
    }

    private static void ThenRequestIsAccepted(Exception? error) => Assert.Null(error);

    private static void ThenRequestIsRejected(Exception? error, string code) =>
        Assert.Equal(code, Assert.IsType<CollaborationFault>(error).Code);
}
