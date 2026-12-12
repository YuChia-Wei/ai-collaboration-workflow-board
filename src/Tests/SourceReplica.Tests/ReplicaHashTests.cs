using System.Text;
using System.Text.Json.Nodes;
using SourceReplica.Domains;
using Xunit;

namespace SourceReplica.Tests;

public sealed class ReplicaHashTests
{
    private const string EmptySha256 = "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    [Fact]
    public void Bytes_EmptyArray_MatchesHardcodedSha256()
    {
        Assert.Equal(EmptySha256, ReplicaHash.Bytes([]));
    }

    [Fact]
    public void Bytes_And_ManifestDigest_MatchContractExamples()
    {
        var chunkBytes = Encoding.UTF8.GetBytes("sample\n");
        Assert.Equal(
            "sha256:aaf9ff488e0767da5ea1d56118e6f65a16c5633b0cefc1fa089bd3ab1810613d",
            ReplicaHash.Bytes(chunkBytes));

        var manifest = JsonNode.Parse("""
            {
              "source": {
                "id": "framework-sqlite"
              },
              "workflow": {
                "id": "WF-001",
                "title": "Sample workflow",
                "status": "active"
              },
              "files": [
                {
                  "path": "tasks/task.md",
                  "mode": "100644",
                  "size": 7,
                  "sha256": "sha256:aaf9ff488e0767da5ea1d56118e6f65a16c5633b0cefc1fa089bd3ab1810613d"
                }
              ]
            }
            """)!;

        Assert.Equal(
            "sha256:1aa7fbe21b168007b76606ac36a4c1c839d018b809996290d0b0d1690312afb8",
            ReplicaHash.Digest(manifest));
    }

    [Fact]
    public void Canonical_SortsKeysByStrictUtf16Order()
    {
        var obj = new JsonObject
        {
            ["\uFFFF"] = 1,
            ["\U00010000"] = 2,
            ["b"] = 3,
            ["A"] = 4,
            ["a"] = 5
        };

        var canonical = ReplicaHash.Canonical(obj);
        Assert.Equal("{\"A\":4,\"a\":5,\"b\":3,\"\U00010000\":2,\"\uFFFF\":1}", canonical);
    }

    [Fact]
    public void Canonical_UsesEcmaScriptEscapingWithoutUnicodeNormalization()
    {
        var obj = new JsonObject
        {
            ["ascii"] = "<>&'+\"\\\b\f\n\r\t\u0001\u001f",
            ["nfd"] = "e\u0301",
            ["nfc"] = "\u00e9",
            ["lone"] = "\uD800"
        };

        var canonical = ReplicaHash.Canonical(obj);
        Assert.Equal(
            "{\"ascii\":\"<>&'+\\\"\\\\\\b\\f\\n\\r\\t\\u0001\\u001f\",\"lone\":\"\\ud800\",\"nfc\":\"\u00e9\",\"nfd\":\"e\u0301\"}",
            canonical);
        Assert.NotEqual(ReplicaHash.Digest(JsonValue.Create("e\u0301")), ReplicaHash.Digest(JsonValue.Create("\u00e9")));
    }

    [Fact]
    public void Canonical_AcceptsSafeIntegersAndRejectsUnsafeNumbersAndNegativeZero()
    {
        Assert.Equal("9007199254740991", ReplicaHash.Canonical(JsonValue.Create(9_007_199_254_740_991L)));
        Assert.Equal("-9007199254740991", ReplicaHash.Canonical(JsonValue.Create(-9_007_199_254_740_991L)));
        Assert.Equal("0", ReplicaHash.Canonical(JsonValue.Create(0)));
        Assert.Equal("null", ReplicaHash.Canonical(null));

        Assert.Throws<ReplicaFault>(() => ReplicaHash.Canonical(JsonValue.Create(9_007_199_254_740_992L)));
        Assert.Throws<ReplicaFault>(() => ReplicaHash.Canonical(JsonValue.Create(-9_007_199_254_740_992L)));
        Assert.Throws<ReplicaFault>(() => ReplicaHash.Canonical(JsonValue.Create(1.5)));
        Assert.Throws<ReplicaFault>(() => ReplicaHash.Canonical(JsonValue.Create(-0.0)));
        Assert.Throws<ReplicaFault>(() => ReplicaHash.Canonical(JsonValue.Create(double.NaN)));
        Assert.Throws<ReplicaFault>(() => ReplicaHash.Canonical(JsonValue.Create(double.PositiveInfinity)));
        Assert.Throws<ReplicaFault>(() => ReplicaHash.Canonical(JsonNode.Parse("-0")));
        Assert.Throws<ReplicaFault>(() => ReplicaHash.Canonical(JsonNode.Parse("1.25")));
    }

    [Fact]
    public void ReplicaFault_ExposesCodeStatusAndMessage()
    {
        var fault = new ReplicaFault("invalid_canonical_number", 400);
        Assert.Equal("invalid_canonical_number", fault.Code);
        Assert.Equal(400, fault.Status);
        Assert.Equal("invalid_canonical_number", fault.Message);
    }
}
