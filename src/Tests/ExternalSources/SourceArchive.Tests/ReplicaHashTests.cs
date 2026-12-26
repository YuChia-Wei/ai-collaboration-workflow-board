using System.Text;
using System.Text.Json.Nodes;
using SourceArchive.Domains;
using Xunit;

namespace SourceArchive.Tests;

public sealed class ReplicaHashTests
{
    private const string EmptySha256 = "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    [Fact]
    public void Bytes_EmptyArray_MatchesHardcodedSha256()
    {
        var emptyFile = GivenFileContent("");

        var digest = WhenHashingFile(emptyFile);

        ThenDigestMatchesContract(EmptySha256, digest);
    }

    [Fact]
    public void Bytes_And_ManifestDigest_MatchContractExamples()
    {
        var chunk = GivenFileContent("sample\n");
        var manifest = GivenSampleWorkflowManifest();

        var chunkDigest = WhenHashingFile(chunk);
        var manifestDigest = WhenHashingManifest(manifest);

        ThenDigestMatchesContract("sha256:aaf9ff488e0767da5ea1d56118e6f65a16c5633b0cefc1fa089bd3ab1810613d", chunkDigest);
        ThenDigestMatchesContract("sha256:1aa7fbe21b168007b76606ac36a4c1c839d018b809996290d0b0d1690312afb8", manifestDigest);
    }

    [Fact]
    public void Canonical_SortsKeysByStrictUtf16Order()
    {
        var keys = GivenMixedCaseAndSupplementaryKeys();

        var canonical = WhenEncodingManifest(keys);

        ThenKeysFollowUtf16Order(canonical);
    }

    [Fact]
    public void Canonical_UsesEcmaScriptEscapingWithoutUnicodeNormalization()
    {
        var text = GivenEquivalentSpellingsAndEscapedCharacters();

        var canonical = WhenEncodingManifest(text);

        ThenEscapesPreserveTheOriginalCodePoints(canonical);
    }

    [Fact]
    public void Canonical_AcceptsSafeIntegersAndRejectsUnsafeNumbersAndNegativeZero()
    {
        var examples = GivenNumbersAtTheContractLimits();

        foreach (var (value, expected) in examples)
        {
            var result = WhenEncodingNumber(value);

            ThenOnlyExactIntegersAndNullAreAccepted(result, expected);
        }
    }

    [Fact]
    public void ReplicaFault_ExposesCodeStatusAndMessage()
    {
        var (code, status) = GivenInvalidNumberRejection();

        var fault = WhenRejectingManifest(code, status);

        ThenFaultIdentifiesInvalidNumber(fault);
    }

    private static (string Code, int Status) GivenInvalidNumberRejection() => ("invalid_canonical_number", 400);

    private static byte[] GivenFileContent(string text) => Encoding.UTF8.GetBytes(text);

    private static JsonNode GivenSampleWorkflowManifest() =>
        JsonNode.Parse("""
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

    private static JsonObject GivenMixedCaseAndSupplementaryKeys() =>
        new JsonObject
        {
            ["\uFFFF"] = 1,
            ["\U00010000"] = 2,
            ["b"] = 3,
            ["A"] = 4,
            ["a"] = 5
        };

    private static JsonObject GivenEquivalentSpellingsAndEscapedCharacters() =>
        new JsonObject
        {
            ["ascii"] = "<>&'+\"\\\b\f\n\r\t\u0001\u001f",
            ["nfd"] = "e\u0301",
            ["nfc"] = "\u00e9",
            ["lone"] = "\uD800"
        };

    // A missing expected string denotes rejection. The JSON null value encodes as the text "null".
    private static (JsonNode? Value, string? Expected)[] GivenNumbersAtTheContractLimits() =>
    [
        (JsonValue.Create(9_007_199_254_740_991L), "9007199254740991"),
        (JsonValue.Create(-9_007_199_254_740_991L), "-9007199254740991"),
        (JsonValue.Create(0), "0"),
        (null, "null"),
        (JsonValue.Create(9_007_199_254_740_992L), null),
        (JsonValue.Create(-9_007_199_254_740_992L), null),
        (JsonValue.Create(1.5), null),
        (JsonValue.Create(-0.0), null),
        (JsonValue.Create(double.NaN), null),
        (JsonValue.Create(double.PositiveInfinity), null),
        (JsonNode.Parse("-0"), null),
        (JsonNode.Parse("1.25"), null)
    ];

    private static string WhenHashingFile(byte[] bytes) => ReplicaHash.Bytes(bytes);
    private static string WhenHashingManifest(JsonNode manifest) => ReplicaHash.Digest(manifest);
    private static string WhenEncodingManifest(JsonNode manifest) => ReplicaHash.Canonical(manifest);
    private static ReplicaFault WhenRejectingManifest(string code, int status) => new(code, status);

    private static (string? Text, Exception? Error) WhenEncodingNumber(JsonNode? number)
    {
        string? text = null;
        var error = Record.Exception(() => { text = ReplicaHash.Canonical(number); });
        return (text, error);
    }

    private static void ThenDigestMatchesContract(string expected, string actual) => Assert.Equal(expected, actual);

    private static void ThenKeysFollowUtf16Order(string canonical) =>
        Assert.Equal("{\"A\":4,\"a\":5,\"b\":3,\"\U00010000\":2,\"\uFFFF\":1}", canonical);

    private static void ThenEscapesPreserveTheOriginalCodePoints(string canonical)
    {
        Assert.Equal(
            "{\"ascii\":\"<>&'+\\\"\\\\\\b\\f\\n\\r\\t\\u0001\\u001f\",\"lone\":\"\\ud800\",\"nfc\":\"\u00e9\",\"nfd\":\"e\u0301\"}",
            canonical);
        Assert.NotEqual(ReplicaHash.Digest(JsonValue.Create("e\u0301")), ReplicaHash.Digest(JsonValue.Create("\u00e9")));
    }

    private static void ThenOnlyExactIntegersAndNullAreAccepted((string? Text, Exception? Error) result, string? expected)
    {
        if (expected is null)
            Assert.IsType<ReplicaFault>(result.Error);
        else
        {
            Assert.Null(result.Error);
            Assert.Equal(expected, result.Text);
        }
    }

    private static void ThenFaultIdentifiesInvalidNumber(ReplicaFault fault)
    {
        Assert.Equal("invalid_canonical_number", fault.Code);
        Assert.Equal(400, fault.Status);
        Assert.Equal("invalid_canonical_number", fault.Message);
    }
}
