#nullable enable
using System;
using System.Collections.Generic;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using SourceArchive.Domains;
using static SourceArchive.Applications.ReplicaProtocol;

namespace SourceArchive.Sqlite;

public sealed partial class SqliteSourceReplica
{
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
        const int limit = 1024;
        if (path.Length > limit)
        {
            var count = 0;
            foreach (var _ in path.EnumerateRunes())
                if (++count > limit) return false;
        }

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
