#nullable enable
using System;
using System.Collections.Generic;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.Data.Sqlite;
using SourceReplica.Domains;

namespace WorkflowBoard.Sqlite;

public sealed partial class SqliteSourceReplica
{
    private JsonNode ExecuteQuery(QueryEnvelope envelope, string actor, bool canPlan)
    {
        return envelope.Query switch
        {
            "replica.capabilities" => ExecuteCapabilities(envelope, canPlan),
            "replica.list" => ExecuteList(envelope, actor),
            "replica.read" => ExecuteRead(envelope, actor),
            "replica.manifest" => ExecuteManifest(envelope, actor),
            "replica.board" => ExecuteBoard(envelope, actor),
            "replica.file.chunk" => ExecuteFileChunk(envelope, actor),
            "replica.chunks.read" => ExecuteChunksRead(envelope, actor),
            "replica.operation.get" => ExecuteOperationGet(envelope, actor),
            _ => throw new ReplicaFault("unknown_query", 400)
        };
    }

    private JsonNode ExecuteCapabilities(QueryEnvelope envelope, bool canPlan)
    {
        RequireExactKeys(envelope.Payload);

        using var conn = Open();
        using var tx = conn.BeginTransaction(deferred: true);
        EnsureProjectExists(conn, tx, envelope.ProjectRef);

        return new JsonObject
        {
            ["service_contract_version"] = ContractVersion,
            ["authority"] = "source",
            ["replica_read_only"] = true,
            ["project_ref"] = CreateProjectRefNode(envelope.ProjectRef),
            ["commands"] = !canPlan ? new JsonArray() : new JsonArray
            {
                "replica.begin",
                "replica.chunk.put",
                "replica.activate"
            },
            ["queries"] = new JsonArray
            {
                "replica.capabilities",
                "replica.list",
                "replica.read",
                "replica.manifest",
                "replica.board",
                "replica.file.chunk",
                "replica.chunks.read",
                "replica.operation.get"
            },
            ["limits"] = new JsonObject
            {
                ["request_bytes"] = MaxRequestBytes, ["manifest_bytes"] = MaxManifestBytes,
                ["chunk_bytes"] = MaxChunkBytes, ["chunks_per_command"] = MaxChunkBatchCount,
                ["file_bytes"] = MaxFileBytes, ["version_bytes"] = MaxVersionBytes,
                ["files"] = MaxFilesPerVersion, ["page"] = MaxPageLimit
            }
        };
    }

    private JsonNode ExecuteList(QueryEnvelope envelope, string actor)
    {
        RequireExactKeys(envelope.Payload, "limit", "cursor");
        var limit = RequireInt32InRange(envelope.Payload, "limit", 1, MaxPageLimit);
        var cursorToken = RequireNullableString(envelope.Payload, "cursor");

        using var conn = Open();
        using var tx = conn.BeginTransaction(deferred: true);
        EnsureProjectExists(conn, tx, envelope.ProjectRef);

        var secret = LoadCursorSecret(conn, tx);
        (string AfterSourceId, string AfterWorkflowId)? cursorPos = null;
        if (cursorToken is not null)
        {
            cursorPos = DecodeAndVerifyCursor(secret, cursorToken, actor, envelope.ProjectRef, limit);
        }

        var rows = LoadPublishedHeadsPage(conn, tx, actor, envelope.ProjectRef, cursorPos, limit + 1);
        var items = new JsonArray();
        var response = new JsonObject
        {
            ["project_ref"] = CreateProjectRefNode(envelope.ProjectRef),
            ["items"] = items,
            ["has_more"] = false,
            ["cursor"] = null
        };

        var maxToTake = Math.Min(rows.Count, limit);
        var stoppedEarly = false;
        string? lastSourceId = null;
        string? lastWorkflowId = null;

        for (var i = 0; i < maxToTake; i++)
        {
            var row = rows[i];
            var itemNode = new JsonObject
            {
                ["source_id"] = row.SourceId,
                ["workflow_id"] = row.WorkflowId,
                ["source_revision"] = row.SourceRevision,
                ["revision"] = row.Revision,
                ["manifest_hash"] = row.ManifestHash,
                ["workflow"] = JsonNode.Parse(row.WorkflowJson),
                ["complete"] = true
            };

            items.Add(itemNode);
            var probeCursor = EncodeCursor(secret, actor, envelope.ProjectRef, limit, row.SourceId, row.WorkflowId);
            response["has_more"] = true;
            response["cursor"] = probeCursor;
            var probeBytes = Encoding.UTF8.GetByteCount(ReplicaHash.Canonical(response));
            if (probeBytes > MaxListResponseBytes && items.Count > 1)
            {
                items.RemoveAt(items.Count - 1);
                stoppedEarly = true;
                break;
            }

            lastSourceId = row.SourceId;
            lastWorkflowId = row.WorkflowId;
        }

        var hasMore = stoppedEarly || rows.Count > items.Count;
        response["has_more"] = hasMore;
        response["cursor"] = hasMore && lastSourceId is not null && lastWorkflowId is not null
            ? EncodeCursor(secret, actor, envelope.ProjectRef, limit, lastSourceId, lastWorkflowId)
            : null;

        return response;
    }

    private JsonNode ExecuteRead(QueryEnvelope envelope, string actor)
    {
        RequireExactKeys(envelope.Payload, "source_id", "workflow_id", "source_revision");
        var sourceId = RequireValidId(envelope.Payload, "source_id");
        var workflowId = RequireValidId(envelope.Payload, "workflow_id");
        var sourceRevision = RequireValidId(envelope.Payload, "source_revision");

        using var conn = Open();
        using var tx = conn.BeginTransaction(deferred: true);
        EnsureProjectExists(conn, tx, envelope.ProjectRef);

        var versionKey = new VersionKey(
            actor,
            envelope.ProjectRef.StoreId,
            envelope.ProjectRef.ProjectId,
            sourceId,
            workflowId,
            sourceRevision);
        var version = RequirePublishedVersion(conn, tx, versionKey);
        var manifestObj = ParseStoredManifest(version);

        var metadata = new JsonObject();
        foreach (var kv in manifestObj)
        {
            if (string.Equals(kv.Key, "files", StringComparison.Ordinal))
            {
                continue;
            }

            metadata[kv.Key] = kv.Value?.DeepClone();
        }

        return new JsonObject
        {
            ["project_ref"] = CreateProjectRefNode(envelope.ProjectRef),
            ["source_id"] = sourceId,
            ["workflow_id"] = workflowId,
            ["source_revision"] = sourceRevision,
            ["revision"] = version.BoardRevision!.Value,
            ["manifest_hash"] = version.ManifestHash,
            ["file_count"] = version.FileCount,
            ["total_bytes"] = version.TotalBytes,
            ["complete"] = true,
            ["metadata"] = metadata
        };
    }

    private JsonNode ExecuteManifest(QueryEnvelope envelope, string actor)
    {
        RequireExactKeys(envelope.Payload, "source_id", "workflow_id", "source_revision", "offset", "limit");
        var sourceId = RequireValidId(envelope.Payload, "source_id");
        var workflowId = RequireValidId(envelope.Payload, "workflow_id");
        var sourceRevision = RequireValidId(envelope.Payload, "source_revision");
        var offset = RequireInt32InRange(envelope.Payload, "offset", 0, int.MaxValue);
        var limit = RequireInt32InRange(envelope.Payload, "limit", 1, MaxPageLimit);

        using var conn = Open();
        using var tx = conn.BeginTransaction(deferred: true);
        EnsureProjectExists(conn, tx, envelope.ProjectRef);

        var versionKey = new VersionKey(
            actor,
            envelope.ProjectRef.StoreId,
            envelope.ProjectRef.ProjectId,
            sourceId,
            workflowId,
            sourceRevision);
        var version = RequirePublishedVersion(conn, tx, versionKey);

        var files = new JsonArray();
        using (var cmd = conn.CreateCommand())
        {
            cmd.Transaction = tx;
            cmd.CommandText = """
                SELECT record_json
                FROM source_replica_files
                WHERE owner = $owner
                  AND store_id = $store_id
                  AND project_id = $project_id
                  AND source_id = $source_id
                  AND workflow_id = $workflow_id
                  AND source_revision = $source_revision
                ORDER BY file_index ASC
                LIMIT $limit OFFSET $offset;
                """;
            BindVersionKey(cmd, versionKey);
            cmd.Parameters.AddWithValue("$limit", limit);
            cmd.Parameters.AddWithValue("$offset", offset);

            using var reader = cmd.ExecuteReader();
            while (reader.Read())
            {
                var recordNode = JsonNode.Parse(reader.GetString(0))
                    ?? throw new ReplicaFault("corrupt_content", 500);
                files.Add(recordNode);
            }
        }

        var hasMore = (long)offset + files.Count < version.FileCount;
        return new JsonObject
        {
            ["project_ref"] = CreateProjectRefNode(envelope.ProjectRef),
            ["source_id"] = sourceId,
            ["workflow_id"] = workflowId,
            ["source_revision"] = sourceRevision,
            ["revision"] = version.BoardRevision!.Value,
            ["manifest_hash"] = version.ManifestHash,
            ["offset"] = offset,
            ["complete"] = true,
            ["total"] = version.FileCount,
            ["has_more"] = hasMore,
            ["files"] = files
        };
    }

    private JsonNode ExecuteBoard(QueryEnvelope envelope, string actor)
    {
        RequireExactKeys(envelope.Payload, "source_id", "workflow_id", "source_revision", "offset", "limit");
        var sourceId = RequireValidId(envelope.Payload, "source_id");
        var workflowId = RequireValidId(envelope.Payload, "workflow_id");
        var sourceRevision = RequireValidId(envelope.Payload, "source_revision");
        var offset = RequireInt32InRange(envelope.Payload, "offset", 0, int.MaxValue);
        var limit = RequireInt32InRange(envelope.Payload, "limit", 1, MaxPageLimit);

        using var conn = Open();
        using var tx = conn.BeginTransaction(deferred: true);
        EnsureProjectExists(conn, tx, envelope.ProjectRef);

        var versionKey = new VersionKey(
            actor,
            envelope.ProjectRef.StoreId,
            envelope.ProjectRef.ProjectId,
            sourceId,
            workflowId,
            sourceRevision);
        var version = RequirePublishedVersion(conn, tx, versionKey);
        var manifestObj = ParseStoredManifest(version);

        var fileEntries = LoadAllFiles(conn, tx, versionKey);
        if (fileEntries.Count != version.FileCount)
        {
            throw new ReplicaFault("corrupt_content", 500);
        }

        var verifiedFiles = new Dictionary<string, byte[]>(fileEntries.Count, StringComparer.Ordinal);
        for (var i = 0; i < fileEntries.Count; i++)
        {
            var entry = fileEntries[i];
            var bytes = VerifyAndAssembleFile(conn, tx, versionKey, entry, faultStatus: 500);
            verifiedFiles[entry.Path] = bytes;
        }

        JsonNode projectedNode = SourceBoard.Project(manifestObj, verifiedFiles, offset, limit);
        var projectedObj = projectedNode.AsObject();

        var response = new JsonObject
        {
            ["project_ref"] = CreateProjectRefNode(envelope.ProjectRef),
            ["source_id"] = sourceId,
            ["workflow_id"] = workflowId,
            ["source_revision"] = sourceRevision,
            ["revision"] = version.BoardRevision!.Value,
            ["manifest_hash"] = version.ManifestHash,
            ["complete"] = true
        };

        foreach (var kv in projectedObj)
        {
            if (kv.Key is "project_ref" or "source_id" or "workflow_id" or "source_revision" or "revision" or "manifest_hash" or "complete")
            {
                continue;
            }

            response[kv.Key] = kv.Value?.DeepClone();
        }

        var responseBytes = Encoding.UTF8.GetByteCount(ReplicaHash.Canonical(response));
        if (responseBytes > MaxBoardResponseBytes && response["tasks"] is JsonArray tasks)
        {
            while (responseBytes > MaxBoardResponseBytes && tasks.Count > 0)
            {
                tasks.RemoveAt(tasks.Count - 1);
                response["has_more"] = true;
                responseBytes = Encoding.UTF8.GetByteCount(ReplicaHash.Canonical(response));
            }
        }

        return response;
    }

    private JsonNode ExecuteFileChunk(QueryEnvelope envelope, string actor)
    {
        RequireExactKeys(envelope.Payload, "source_id", "workflow_id", "source_revision", "path", "index");
        var sourceId = RequireValidId(envelope.Payload, "source_id");
        var workflowId = RequireValidId(envelope.Payload, "workflow_id");
        var sourceRevision = RequireValidId(envelope.Payload, "source_revision");
        var path = RequireValidPath(envelope.Payload, "path");
        var index = RequireInt32InRange(envelope.Payload, "index", 0, int.MaxValue);

        using var conn = Open();
        using var tx = conn.BeginTransaction(deferred: true);
        EnsureProjectExists(conn, tx, envelope.ProjectRef);

        var versionKey = new VersionKey(
            actor,
            envelope.ProjectRef.StoreId,
            envelope.ProjectRef.ProjectId,
            sourceId,
            workflowId,
            sourceRevision);
        var version = RequirePublishedVersion(conn, tx, versionKey);
        var verified = LoadVerifiedChunk(conn, tx, versionKey, path, index);

        return new JsonObject
        {
            ["project_ref"] = CreateProjectRefNode(envelope.ProjectRef),
            ["source_id"] = sourceId,
            ["workflow_id"] = workflowId,
            ["source_revision"] = sourceRevision,
            ["revision"] = version.BoardRevision!.Value,
            ["manifest_hash"] = version.ManifestHash,
            ["path"] = path,
            ["index"] = index,
            ["complete"] = true,
            ["content_base64"] = Convert.ToBase64String(verified.Content),
            ["chunk_hash"] = verified.ChunkHash
        };
    }

    private JsonNode ExecuteChunksRead(QueryEnvelope envelope, string actor)
    {
        RequireExactKeys(envelope.Payload, "source_id", "workflow_id", "source_revision", "refs", "max_response_bytes");
        var sourceId = RequireValidId(envelope.Payload, "source_id");
        var workflowId = RequireValidId(envelope.Payload, "workflow_id");
        var sourceRevision = RequireValidId(envelope.Payload, "source_revision");
        var refsArray = RequireArray(envelope.Payload, "refs");
        if (refsArray.Count < 1 || refsArray.Count > MaxChunkReadRefs)
        {
            throw new ReplicaFault("invalid_chunk_refs", 400);
        }

        var maxResponseBytes = RequireInt32InRange(
            envelope.Payload,
            "max_response_bytes",
            MinBatchReadResponseBytes,
            MaxBatchReadResponseBytes);

        var refs = new ChunkRef[refsArray.Count];
        for (var i = 0; i < refsArray.Count; i++)
        {
            if (refsArray[i] is not JsonObject refObj)
            {
                throw new ReplicaFault("invalid_chunk_ref", 400);
            }

            RequireExactKeys(refObj, "path", "index");
            var path = RequireValidPath(refObj, "path");
            var index = RequireInt32InRange(refObj, "index", 0, int.MaxValue);
            refs[i] = new ChunkRef(path, index);
        }

        using var conn = Open();
        using var tx = conn.BeginTransaction(deferred: true);
        EnsureProjectExists(conn, tx, envelope.ProjectRef);

        var versionKey = new VersionKey(
            actor,
            envelope.ProjectRef.StoreId,
            envelope.ProjectRef.ProjectId,
            sourceId,
            workflowId,
            sourceRevision);
        var version = RequirePublishedVersion(conn, tx, versionKey);

        var loadedChunks = new (ChunkRef Ref, string ChunkHash, byte[] Content)[refs.Length];
        for (var i = 0; i < refs.Length; i++)
        {
            var verified = LoadVerifiedChunk(conn, tx, versionKey, refs[i].Path, refs[i].Index);
            loadedChunks[i] = (refs[i], verified.ChunkHash, verified.Content);
        }

        var chunksArray = new JsonArray();
        var remainingArray = new JsonArray();
        for (var i = 0; i < refs.Length; i++)
        {
            remainingArray.Add(new JsonObject
            {
                ["path"] = refs[i].Path,
                ["index"] = refs[i].Index
            });
        }

        var response = new JsonObject
        {
            ["project_ref"] = CreateProjectRefNode(envelope.ProjectRef),
            ["source_id"] = sourceId,
            ["workflow_id"] = workflowId,
            ["source_revision"] = sourceRevision,
            ["revision"] = version.BoardRevision!.Value,
            ["manifest_hash"] = version.ManifestHash,
            ["complete"] = true,
            ["chunks"] = chunksArray,
            ["has_more"] = true,
            ["remaining"] = remainingArray
        };

        for (var i = 0; i < loadedChunks.Length; i++)
        {
            var item = loadedChunks[i];
            var chunkNode = new JsonObject
            {
                ["path"] = item.Ref.Path,
                ["index"] = item.Ref.Index,
                ["content_base64"] = Convert.ToBase64String(item.Content),
                ["chunk_hash"] = item.ChunkHash
            };

            var removedRef = remainingArray[0];
            remainingArray.RemoveAt(0);
            chunksArray.Add(chunkNode);
            response["has_more"] = remainingArray.Count > 0;

            var bytes = Encoding.UTF8.GetByteCount(ReplicaHash.Canonical(response));
            if (bytes > maxResponseBytes)
            {
                chunksArray.RemoveAt(chunksArray.Count - 1);
                remainingArray.Insert(0, removedRef);
                response["has_more"] = remainingArray.Count > 0;
                if (chunksArray.Count == 0)
                {
                    throw new ReplicaFault("response_too_large", 413);
                }

                break;
            }
        }

        response["has_more"] = remainingArray.Count > 0;
        return response;
    }

    private JsonNode ExecuteOperationGet(QueryEnvelope envelope, string actor)
    {
        RequireExactKeys(envelope.Payload, "operation_id");
        var operationId = RequireValidId(envelope.Payload, "operation_id");

        using var conn = Open();
        using var tx = conn.BeginTransaction(deferred: true);
        EnsureProjectExists(conn, tx, envelope.ProjectRef);

        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = """
            SELECT status, receipt_json
            FROM source_replica_operations
            WHERE owner = $owner
              AND store_id = $store_id
              AND project_id = $project_id
              AND operation_id = $operation_id
            LIMIT 1;
            """;
        cmd.Parameters.AddWithValue("$owner", actor);
        cmd.Parameters.AddWithValue("$store_id", envelope.ProjectRef.StoreId);
        cmd.Parameters.AddWithValue("$project_id", envelope.ProjectRef.ProjectId);
        cmd.Parameters.AddWithValue("$operation_id", operationId);

        using var reader = cmd.ExecuteReader();
        if (!reader.Read())
        {
            return new JsonObject
            {
                ["project_ref"] = CreateProjectRefNode(envelope.ProjectRef),
                ["operation_id"] = operationId,
                ["outcome"] = StatusUnknown
            };
        }

        var status = reader.GetString(0);
        var receiptJson = reader.GetString(1);
        var receiptNode = JsonNode.Parse(receiptJson) ?? throw new ReplicaFault("corrupt_receipt", 500);
        return new JsonObject
        {
            ["project_ref"] = CreateProjectRefNode(envelope.ProjectRef),
            ["operation_id"] = operationId,
            ["outcome"] = status,
            ["receipt"] = receiptNode
        };
    }

    private static VersionRecord RequirePublishedVersion(SqliteConnection conn, SqliteTransaction tx, VersionKey key)
    {
        var version = LoadVersion(conn, tx, key);
        if (version is null
            || !string.Equals(version.State, StatePublished, StringComparison.Ordinal)
            || version.BoardRevision is null)
        {
            throw new ReplicaFault("version_not_found", 404);
        }

        return version;
    }

    private static JsonObject ParseStoredManifest(VersionRecord version)
    {
        var node = JsonNode.Parse(version.ManifestJson);
        if (node is not JsonObject obj
            || !string.Equals(ReplicaHash.Digest(obj), version.ManifestHash, StringComparison.Ordinal))
        {
            throw new ReplicaFault("corrupt_content", 500);
        }

        return obj;
    }

    private static (string ChunkHash, byte[] Content) LoadVerifiedChunk(
        SqliteConnection conn,
        SqliteTransaction tx,
        VersionKey versionKey,
        string path,
        int index)
    {
        var fileSize = LoadFileSize(conn, tx, versionKey, path);
        if (fileSize is null)
        {
            throw new ReplicaFault("file_not_found", 404);
        }

        var expectedChunkCount = ComputeChunkCount(fileSize.Value);
        if (expectedChunkCount == 0 || index >= expectedChunkCount)
        {
            throw new ReplicaFault("chunk_not_found", 404);
        }

        var stored = LoadChunk(conn, tx, versionKey, path, index);
        if (stored is null)
        {
            throw new ReplicaFault("chunk_not_found", 404);
        }

        var expectedLen = ComputeExpectedChunkLength(fileSize.Value, index, expectedChunkCount);
        if (stored.Value.Content.Length != expectedLen
            || !string.Equals(ReplicaHash.Bytes(stored.Value.Content), stored.Value.ChunkHash, StringComparison.Ordinal))
        {
            throw new ReplicaFault("corrupt_content", 500);
        }

        return stored.Value;
    }

    private sealed record PublishedHeadRow(
        string SourceId,
        string WorkflowId,
        string SourceRevision,
        long Revision,
        string ManifestHash,
        string WorkflowJson);

    private static List<PublishedHeadRow> LoadPublishedHeadsPage(
        SqliteConnection conn,
        SqliteTransaction tx,
        string owner,
        ProjectRef projectRef,
        (string AfterSourceId, string AfterWorkflowId)? cursorPos,
        int take)
    {
        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        if (cursorPos is null)
        {
            cmd.CommandText = """
                SELECT h.source_id, h.workflow_id, h.current_source_revision, h.revision, h.current_manifest_hash,
                       json_extract(v.manifest_json, '$.workflow')
                FROM source_replica_heads h
                INNER JOIN source_replica_versions v
                    ON v.owner = h.owner
                   AND v.store_id = h.store_id
                   AND v.project_id = h.project_id
                   AND v.source_id = h.source_id
                   AND v.workflow_id = h.workflow_id
                   AND v.source_revision = h.current_source_revision
                WHERE h.owner = $owner
                  AND h.store_id = $store_id
                  AND h.project_id = $project_id
                  AND v.state = $published
                ORDER BY h.source_id COLLATE BINARY ASC, h.workflow_id COLLATE BINARY ASC
                LIMIT $take;
                """;
        }
        else
        {
            cmd.CommandText = """
                SELECT h.source_id, h.workflow_id, h.current_source_revision, h.revision, h.current_manifest_hash,
                       json_extract(v.manifest_json, '$.workflow')
                FROM source_replica_heads h
                INNER JOIN source_replica_versions v
                    ON v.owner = h.owner
                   AND v.store_id = h.store_id
                   AND v.project_id = h.project_id
                   AND v.source_id = h.source_id
                   AND v.workflow_id = h.workflow_id
                   AND v.source_revision = h.current_source_revision
                WHERE h.owner = $owner
                  AND h.store_id = $store_id
                  AND h.project_id = $project_id
                  AND v.state = $published
                  AND (
                      h.source_id COLLATE BINARY > $after_source_id
                      OR (h.source_id COLLATE BINARY = $after_source_id AND h.workflow_id COLLATE BINARY > $after_workflow_id)
                  )
                ORDER BY h.source_id COLLATE BINARY ASC, h.workflow_id COLLATE BINARY ASC
                LIMIT $take;
                """;
            cmd.Parameters.AddWithValue("$after_source_id", cursorPos.Value.AfterSourceId);
            cmd.Parameters.AddWithValue("$after_workflow_id", cursorPos.Value.AfterWorkflowId);
        }

        cmd.Parameters.AddWithValue("$owner", owner);
        cmd.Parameters.AddWithValue("$store_id", projectRef.StoreId);
        cmd.Parameters.AddWithValue("$project_id", projectRef.ProjectId);
        cmd.Parameters.AddWithValue("$published", StatePublished);
        cmd.Parameters.AddWithValue("$take", take);

        var rows = new List<PublishedHeadRow>();
        using var reader = cmd.ExecuteReader();
        while (reader.Read())
        {
            rows.Add(new PublishedHeadRow(
                reader.GetString(0),
                reader.GetString(1),
                reader.GetString(2),
                reader.GetInt64(3),
                reader.GetString(4),
                reader.GetString(5)));
        }

        return rows;
    }

    private static string EncodeCursor(
        byte[] secret,
        string owner,
        ProjectRef projectRef,
        int limit,
        string sourceId,
        string workflowId)
    {
        var payload = new JsonObject
        {
            ["v"] = 1,
            ["owner"] = owner,
            ["store_id"] = projectRef.StoreId,
            ["namespace"] = projectRef.Namespace,
            ["project_id"] = projectRef.ProjectId,
            ["limit"] = limit,
            ["source_id"] = sourceId,
            ["workflow_id"] = workflowId
        };

        var canonicalPayload = ReplicaHash.Canonical(payload);
        var mac = HMACSHA256.HashData(secret, Encoding.UTF8.GetBytes(canonicalPayload));
        var wrapper = new JsonObject
        {
            ["p"] = payload,
            ["m"] = Convert.ToHexString(mac).ToLowerInvariant()
        };

        var wrapperBytes = Encoding.UTF8.GetBytes(ReplicaHash.Canonical(wrapper));
        return Convert.ToBase64String(wrapperBytes)
            .Replace('+', '-')
            .Replace('/', '_')
            .TrimEnd('=');
    }

    private static (string AfterSourceId, string AfterWorkflowId) DecodeAndVerifyCursor(
        byte[] secret,
        string cursor,
        string expectedOwner,
        ProjectRef expectedProjectRef,
        int expectedLimit)
    {
        if (string.IsNullOrEmpty(cursor) || cursor.Length > MaxCursorLength)
        {
            throw new ReplicaFault("invalid_cursor", 400);
        }

        byte[] bytes;
        try
        {
            var normalized = cursor.Replace('-', '+').Replace('_', '/');
            var pad = normalized.Length % 4;
            if (pad == 1)
            {
                throw new ReplicaFault("invalid_cursor", 400);
            }

            if (pad == 2)
            {
                normalized += "==";
            }
            else if (pad == 3)
            {
                normalized += "=";
            }

            bytes = Convert.FromBase64String(normalized);
        }
        catch (ReplicaFault)
        {
            throw;
        }
        catch (FormatException)
        {
            throw new ReplicaFault("invalid_cursor", 400);
        }

        JsonObject wrapper;
        try
        {
            using var doc = JsonDocument.Parse(bytes);
            if (doc.RootElement.ValueKind != JsonValueKind.Object)
            {
                throw new ReplicaFault("invalid_cursor", 400);
            }

            wrapper = ConvertStrictObject(doc.RootElement, 0);
        }
        catch (ReplicaFault)
        {
            throw new ReplicaFault("invalid_cursor", 400);
        }
        catch (JsonException)
        {
            throw new ReplicaFault("invalid_cursor", 400);
        }

        if (wrapper.Count != 2
            || !wrapper.TryGetPropertyValue("p", out var payloadNode)
            || payloadNode is not JsonObject payload
            || !wrapper.TryGetPropertyValue("m", out var macNode)
            || macNode is not JsonValue macVal
            || !macVal.TryGetValue<string>(out var macHex)
            || macHex.Length != 64)
        {
            throw new ReplicaFault("invalid_cursor", 400);
        }

        byte[] providedMac;
        try
        {
            providedMac = Convert.FromHexString(macHex);
        }
        catch (FormatException)
        {
            throw new ReplicaFault("invalid_cursor", 400);
        }

        var canonicalPayload = ReplicaHash.Canonical(payload);
        var expectedMac = HMACSHA256.HashData(secret, Encoding.UTF8.GetBytes(canonicalPayload));
        if (!CryptographicOperations.FixedTimeEquals(providedMac, expectedMac))
        {
            throw new ReplicaFault("invalid_cursor", 400);
        }

        if (payload.Count != 8)
        {
            throw new ReplicaFault("invalid_cursor", 400);
        }

        try
        {
            var version = RequireInt32InRange(payload, "v", 1, 1);
            if (version != 1)
            {
                throw new ReplicaFault("invalid_cursor", 400);
            }

            var owner = RequireString(payload, "owner");
            var storeId = RequireValidId(payload, "store_id");
            var ns = RequireString(payload, "namespace");
            var projectId = RequireValidId(payload, "project_id");
            var limit = RequireInt32InRange(payload, "limit", 1, MaxPageLimit);
            var sourceId = RequireValidId(payload, "source_id");
            var workflowId = RequireValidId(payload, "workflow_id");

            if (!string.Equals(owner, expectedOwner, StringComparison.Ordinal)
                || !string.Equals(storeId, expectedProjectRef.StoreId, StringComparison.Ordinal)
                || !string.Equals(ns, expectedProjectRef.Namespace, StringComparison.Ordinal)
                || !string.Equals(projectId, expectedProjectRef.ProjectId, StringComparison.Ordinal)
                || limit != expectedLimit)
            {
                throw new ReplicaFault("invalid_cursor", 400);
            }

            return (sourceId, workflowId);
        }
        catch (ReplicaFault)
        {
            throw new ReplicaFault("invalid_cursor", 400);
        }
    }
}
