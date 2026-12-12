#nullable enable
using System;
using System.Collections.Generic;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using SourceReplica.Domains;

namespace WorkflowBoard.Sqlite;

public sealed partial class SqliteSourceReplica
{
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

    private static CommandEnvelope ParseCommandEnvelope(JsonObject envelope)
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

    private static QueryEnvelope ParseQueryEnvelope(JsonObject envelope)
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

    private static ParsedBeginPayload ParseBeginPayload(JsonObject payload)
    {
        RequireExactKeys(payload, "source_id", "workflow_id", "source_revision", "manifest_hash", "manifest");
        var sourceId = RequireValidId(payload, "source_id");
        var workflowId = RequireValidId(payload, "workflow_id");
        var sourceRevision = RequireValidId(payload, "source_revision");
        var manifestHash = RequireValidHash(payload, "manifest_hash");
        var manifest = RequireObject(payload, "manifest");

        var canonicalManifest = ReplicaHash.Canonical(manifest);
        var manifestBytes = Encoding.UTF8.GetByteCount(canonicalManifest);
        if (manifestBytes > MaxManifestBytes)
        {
            throw new ReplicaFault("manifest_too_large", 400);
        }

        var computedManifestHash = ReplicaHash.Digest(manifest);
        if (!string.Equals(computedManifestHash, manifestHash, StringComparison.Ordinal))
        {
            throw new ReplicaFault("manifest_hash_mismatch", 400);
        }

        _ = RequireObject(manifest, "source");
        var workflow = RequireObject(manifest, "workflow");
        var manifestWorkflowId = RequireValidId(workflow, "id");
        if (!string.Equals(manifestWorkflowId, workflowId, StringComparison.Ordinal))
        {
            throw new ReplicaFault("workflow_id_mismatch", 400);
        }

        var workflowTitle = RequireString(workflow, "title");
        var workflowStatus = RequireString(workflow, "status");
        var filesArray = RequireArray(manifest, "files");
        if (filesArray.Count > MaxFilesPerVersion)
        {
            throw new ReplicaFault("too_many_files", 400);
        }

        var seenPaths = new HashSet<string>(StringComparer.Ordinal);
        var fileEntries = new ManifestFileEntry[filesArray.Count];
        long totalBytes = 0;

        for (var i = 0; i < filesArray.Count; i++)
        {
            if (filesArray[i] is not JsonObject fileObj)
            {
                throw new ReplicaFault("invalid_manifest_file", 400);
            }

            var path = RequireValidPath(fileObj, "path");
            if (!seenPaths.Add(path))
            {
                throw new ReplicaFault("duplicate_file_path", 400);
            }

            var mode = RequireValidMode(fileObj, "mode");
            var size = RequireInt64InRange(fileObj, "size", 0, MaxFileBytes);
            var sha256 = RequireValidHash(fileObj, "sha256");

            totalBytes += size;
            if (totalBytes > MaxVersionBytes)
            {
                throw new ReplicaFault("version_too_large", 400);
            }

            var recordJson = ReplicaHash.Canonical(fileObj);
            fileEntries[i] = new ManifestFileEntry(i, path, mode, size, sha256, recordJson);
        }

        return new ParsedBeginPayload(
            sourceId,
            workflowId,
            sourceRevision,
            manifestHash,
            canonicalManifest,
            manifestBytes,
            workflowTitle,
            workflowStatus,
            totalBytes,
            fileEntries);
    }

    private static ParsedChunkPutPayload ParseChunkPutPayload(JsonObject payload)
    {
        RequireExactKeys(payload, "source_id", "workflow_id", "source_revision", "chunks");
        var sourceId = RequireValidId(payload, "source_id");
        var workflowId = RequireValidId(payload, "workflow_id");
        var sourceRevision = RequireValidId(payload, "source_revision");
        var chunksArray = RequireArray(payload, "chunks");
        if (chunksArray.Count < 1 || chunksArray.Count > MaxChunkBatchCount)
        {
            throw new ReplicaFault("invalid_chunk_batch", 400);
        }

        var items = new ChunkWriteItem[chunksArray.Count];
        var seenRefs = new HashSet<(string Path, int Index)>();

        for (var i = 0; i < chunksArray.Count; i++)
        {
            if (chunksArray[i] is not JsonObject chunkObj)
            {
                throw new ReplicaFault("invalid_chunk", 400);
            }

            RequireExactKeys(chunkObj, "path", "index", "content_base64", "chunk_hash");
            var path = RequireValidPath(chunkObj, "path");
            var index = RequireInt32InRange(chunkObj, "index", 0, int.MaxValue);
            if (!seenRefs.Add((path, index)))
            {
                throw new ReplicaFault("duplicate_chunk", 400);
            }

            var base64 = RequireString(chunkObj, "content_base64");
            var rawBytes = DecodeCanonicalBase64(base64);
            if (rawBytes.Length < 1 || rawBytes.Length > MaxChunkBytes)
            {
                throw new ReplicaFault("invalid_chunk_size", 400);
            }

            var chunkHash = RequireValidHash(chunkObj, "chunk_hash");
            var actualHash = ReplicaHash.Bytes(rawBytes);
            if (!string.Equals(actualHash, chunkHash, StringComparison.Ordinal))
            {
                throw new ReplicaFault("chunk_hash_mismatch", 400);
            }

            items[i] = new ChunkWriteItem(path, index, rawBytes, chunkHash);
        }

        return new ParsedChunkPutPayload(sourceId, workflowId, sourceRevision, items);
    }

    private static ParsedActivatePayload ParseActivatePayload(JsonObject payload)
    {
        RequireExactKeys(payload, "source_id", "workflow_id", "source_revision", "manifest_hash");
        var sourceId = RequireValidId(payload, "source_id");
        var workflowId = RequireValidId(payload, "workflow_id");
        var sourceRevision = RequireValidId(payload, "source_revision");
        var manifestHash = RequireValidHash(payload, "manifest_hash");
        return new ParsedActivatePayload(sourceId, workflowId, sourceRevision, manifestHash);
    }

    private static void RequireExactKeys(JsonObject obj, params string[] keys)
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

    private static JsonObject RequireObject(JsonObject obj, string key)
    {
        if (!obj.TryGetPropertyValue(key, out var node) || node is not JsonObject child)
        {
            throw new ReplicaFault("invalid_schema", 400);
        }

        return child;
    }

    private static JsonArray RequireArray(JsonObject obj, string key)
    {
        if (!obj.TryGetPropertyValue(key, out var node) || node is not JsonArray arr)
        {
            throw new ReplicaFault("invalid_schema", 400);
        }

        return arr;
    }

    private static string RequireString(JsonObject obj, string key)
    {
        if (!obj.TryGetPropertyValue(key, out var node)
            || node is not JsonValue value
            || !value.TryGetValue<string>(out var str))
        {
            throw new ReplicaFault("invalid_schema", 400);
        }

        return str;
    }

    private static string? RequireNullableString(JsonObject obj, string key)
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

    private static long RequireInt64InRange(JsonObject obj, string key, long min, long max)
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

    private static int RequireInt32InRange(JsonObject obj, string key, int min, int max)
    {
        var number = RequireInt64InRange(obj, key, min, max);
        return (int)number;
    }

    private static string RequireValidId(JsonObject obj, string key)
    {
        var id = RequireString(obj, key);
        if (!IsValidId(id))
        {
            throw new ReplicaFault("invalid_identifier", 400);
        }

        return id;
    }

    private static bool IsValidId(string value)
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

    private static bool IsAsciiAlnum(char c)
    {
        return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9');
    }

    private static string RequireValidHash(JsonObject obj, string key)
    {
        var hash = RequireString(obj, key);
        if (!IsValidHash(hash))
        {
            throw new ReplicaFault("invalid_hash", 400);
        }

        return hash;
    }

    private static bool IsValidHash(string value)
    {
        if (value.Length != 71 || !value.StartsWith("sha256:", StringComparison.Ordinal))
        {
            return false;
        }

        for (var i = 7; i < 71; i++)
        {
            var c = value[i];
            if (!((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f')))
            {
                return false;
            }
        }

        return true;
    }

    private static string RequireValidMode(JsonObject obj, string key)
    {
        var mode = RequireString(obj, key);
        if (mode.Length != 6)
        {
            throw new ReplicaFault("invalid_mode", 400);
        }

        for (var i = 0; i < 6; i++)
        {
            if (mode[i] < '0' || mode[i] > '7')
            {
                throw new ReplicaFault("invalid_mode", 400);
            }
        }

        return mode;
    }

    private static string RequireValidPath(JsonObject obj, string key)
    {
        var path = RequireString(obj, key);
        if (!IsValidPath(path))
        {
            throw new ReplicaFault("invalid_path", 400);
        }

        return path;
    }

    private static bool IsValidPath(string path)
    {
        if (string.IsNullOrEmpty(path) || path[0] == '/' || path[^1] == '/')
        {
            return false;
        }
        // JSON Schema maxLength counts Unicode scalar values, not UTF-16 code units.
        if (path.Length > 1024 && path.EnumerateRunes().Count() > 1024) return false;

        for (var i = 0; i < path.Length; i++)
        {
            var c = path[i];
            if (c == '\\' || c == ':' || c < 0x20 || c == 0x7F || char.IsControl(c))
            {
                return false;
            }
        }

        var segmentStart = 0;
        for (var i = 0; i <= path.Length; i++)
        {
            if (i == path.Length || path[i] == '/')
            {
                var len = i - segmentStart;
                if (len == 0)
                {
                    return false;
                }

                if (len == 1 && path[segmentStart] == '.')
                {
                    return false;
                }

                if (len == 2 && path[segmentStart] == '.' && path[segmentStart + 1] == '.')
                {
                    return false;
                }

                segmentStart = i + 1;
            }
        }

        return true;
    }

    private static byte[] DecodeCanonicalBase64(string value)
    {
        if (string.IsNullOrEmpty(value) || value.Length % 4 != 0)
        {
            throw new ReplicaFault("invalid_base64", 400);
        }

        for (var i = 0; i < value.Length; i++)
        {
            var c = value[i];
            var validChar = (c >= 'A' && c <= 'Z')
                || (c >= 'a' && c <= 'z')
                || (c >= '0' && c <= '9')
                || c == '+'
                || c == '/'
                || c == '=';
            if (!validChar)
            {
                throw new ReplicaFault("invalid_base64", 400);
            }
        }

        byte[] decoded;
        try
        {
            decoded = Convert.FromBase64String(value);
        }
        catch (FormatException)
        {
            throw new ReplicaFault("invalid_base64", 400);
        }

        var reencoded = Convert.ToBase64String(decoded);
        if (!string.Equals(reencoded, value, StringComparison.Ordinal))
        {
            throw new ReplicaFault("invalid_base64", 400);
        }

        return decoded;
    }
}
