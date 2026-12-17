#nullable enable
using System;
using System.Collections.Generic;
using System.Text.Json.Nodes;
using Microsoft.Data.Sqlite;
using SourceArchive.Domains;
using static SourceArchive.Applications.ReplicaProtocol;

namespace WorkflowBoard.Sqlite;

public sealed partial class SqliteSourceReplica
{
    JsonNode SourceArchive.Applications.ISourceReplica.ExecuteCommand(CommandEnvelope envelope, string requestDigest, string actor)
    {
        return envelope.Command switch
        {
            "replica.begin" => ExecuteBegin(envelope, ParseBeginPayload(envelope.Payload), requestDigest, actor),
            "replica.chunk.put" => ExecuteChunkPut(envelope, ParseChunkPutPayload(envelope.Payload), requestDigest, actor),
            "replica.activate" => ExecuteActivate(envelope, ParseActivatePayload(envelope.Payload), requestDigest, actor),
            _ => throw new ReplicaFault("unknown_command", 400)
        };
    }

    private JsonNode ExecuteBegin(
        CommandEnvelope envelope,
        ParsedBeginPayload payload,
        string requestDigest,
        string actor)
    {
        using var conn = Open();
        using var tx = conn.BeginTransaction(deferred: false);

        EnsureProjectExists(conn, tx, envelope.ProjectRef);

        var replay = TryReplayOperation(conn, tx, actor, envelope.ProjectRef, envelope.OperationId, requestDigest);
        if (replay is not null)
        {
            tx.Commit();
            return replay;
        }

        var headRevision = LoadHeadRevision(
            conn,
            tx,
            actor,
            envelope.ProjectRef,
            payload.SourceId,
            payload.WorkflowId);

        if (envelope.ExpectedRevision != headRevision)
        {
            var rejected = CreateReceipt(
                envelope,
                payload.SourceId,
                payload.WorkflowId,
                payload.SourceRevision, requestDigest,
                headRevision, "revision_conflict");
            SaveOperationReceipt(conn, tx, actor, envelope.ProjectRef, envelope.OperationId, envelope.Command, requestDigest, StatusRejected, rejected);
            tx.Commit();
            return rejected;
        }

        var versionKey = new VersionKey(
            actor,
            envelope.ProjectRef.StoreId,
            envelope.ProjectRef.ProjectId,
            payload.SourceId,
            payload.WorkflowId,
            payload.SourceRevision);

        var existing = LoadVersion(conn, tx, versionKey);
        if (existing is not null)
        {
            if (!string.Equals(existing.ManifestHash, payload.ManifestHash, StringComparison.Ordinal)
                || !string.Equals(existing.ManifestJson, payload.CanonicalManifest, StringComparison.Ordinal))
            {
                throw new ReplicaFault("immutable_conflict", 409);
            }

        }
        else
        {
            var now = NowUtcIso();
            InsertVersion(conn, tx, versionKey, payload, now);
            InsertFiles(conn, tx, versionKey, payload.Files);
        }

        var accepted = CreateReceipt(envelope, payload.SourceId, payload.WorkflowId, payload.SourceRevision, requestDigest, headRevision, null);

        SaveOperationReceipt(conn, tx, actor, envelope.ProjectRef, envelope.OperationId, envelope.Command, requestDigest, StatusAccepted, accepted);
        tx.Commit();
        return accepted;
    }

    private JsonNode ExecuteChunkPut(
        CommandEnvelope envelope,
        ParsedChunkPutPayload payload,
        string requestDigest,
        string actor)
    {
        using var conn = Open();
        using var tx = conn.BeginTransaction(deferred: false);

        EnsureProjectExists(conn, tx, envelope.ProjectRef);

        var replay = TryReplayOperation(conn, tx, actor, envelope.ProjectRef, envelope.OperationId, requestDigest);
        if (replay is not null)
        {
            tx.Commit();
            return replay;
        }

        var headRevision = LoadHeadRevision(
            conn,
            tx,
            actor,
            envelope.ProjectRef,
            payload.SourceId,
            payload.WorkflowId);

        if (envelope.ExpectedRevision != headRevision)
        {
            var rejected = CreateReceipt(
                envelope,
                payload.SourceId,
                payload.WorkflowId,
                payload.SourceRevision, requestDigest,
                headRevision, "revision_conflict");
            SaveOperationReceipt(conn, tx, actor, envelope.ProjectRef, envelope.OperationId, envelope.Command, requestDigest, StatusRejected, rejected);
            tx.Commit();
            return rejected;
        }

        var versionKey = new VersionKey(
            actor,
            envelope.ProjectRef.StoreId,
            envelope.ProjectRef.ProjectId,
            payload.SourceId,
            payload.WorkflowId,
            payload.SourceRevision);

        var existingVersion = LoadVersion(conn, tx, versionKey);
        if (existingVersion is null)
        {
            throw new ReplicaFault("version_not_found", 404);
        }

        for (var i = 0; i < payload.Chunks.Length; i++)
        {
            var chunk = payload.Chunks[i];
            var fileSize = LoadFileSize(conn, tx, versionKey, chunk.Path);
            if (fileSize is null)
            {
                throw new ReplicaFault("unknown_file_path", 400);
            }

            var expectedChunkCount = ComputeChunkCount(fileSize.Value);
            if (expectedChunkCount == 0 || chunk.Index >= expectedChunkCount)
            {
                throw new ReplicaFault("invalid_chunk_index", 400);
            }

            var expectedLen = ComputeExpectedChunkLength(fileSize.Value, chunk.Index, expectedChunkCount);
            if (chunk.RawBytes.Length != expectedLen)
            {
                throw new ReplicaFault("invalid_chunk_size", 400);
            }

            var existingChunk = LoadChunk(conn, tx, versionKey, chunk.Path, chunk.Index);
            if (existingChunk is not null)
            {
                if (!string.Equals(existingChunk.Value.ChunkHash, chunk.ChunkHash, StringComparison.Ordinal)
                    || !existingChunk.Value.Content.AsSpan().SequenceEqual(chunk.RawBytes))
                {
                    throw new ReplicaFault("chunk_conflict", 409);
                }
            }
            else
            {
                if (string.Equals(existingVersion.State, StatePublished, StringComparison.Ordinal))
                {
                    throw new ReplicaFault("immutable_conflict", 409);
                }

                InsertChunk(conn, tx, versionKey, chunk);
            }
        }

        var accepted = CreateReceipt(envelope, payload.SourceId, payload.WorkflowId, payload.SourceRevision, requestDigest, headRevision, null);

        SaveOperationReceipt(conn, tx, actor, envelope.ProjectRef, envelope.OperationId, envelope.Command, requestDigest, StatusAccepted, accepted);
        tx.Commit();
        return accepted;
    }

    private JsonNode ExecuteActivate(
        CommandEnvelope envelope,
        ParsedActivatePayload payload,
        string requestDigest,
        string actor)
    {
        using var conn = Open();
        using var tx = conn.BeginTransaction(deferred: false);

        EnsureProjectExists(conn, tx, envelope.ProjectRef);

        var replay = TryReplayOperation(conn, tx, actor, envelope.ProjectRef, envelope.OperationId, requestDigest);
        if (replay is not null)
        {
            tx.Commit();
            return replay;
        }

        var headRevision = LoadHeadRevision(
            conn,
            tx,
            actor,
            envelope.ProjectRef,
            payload.SourceId,
            payload.WorkflowId);

        if (envelope.ExpectedRevision != headRevision)
        {
            var rejected = CreateReceipt(
                envelope,
                payload.SourceId,
                payload.WorkflowId,
                payload.SourceRevision, requestDigest,
                headRevision, "revision_conflict");
            SaveOperationReceipt(conn, tx, actor, envelope.ProjectRef, envelope.OperationId, envelope.Command, requestDigest, StatusRejected, rejected);
            tx.Commit();
            return rejected;
        }

        var versionKey = new VersionKey(
            actor,
            envelope.ProjectRef.StoreId,
            envelope.ProjectRef.ProjectId,
            payload.SourceId,
            payload.WorkflowId,
            payload.SourceRevision);

        var version = LoadVersion(conn, tx, versionKey);
        if (version is null)
        {
            throw new ReplicaFault("version_not_found", 404);
        }

        if (!string.Equals(version.ManifestHash, payload.ManifestHash, StringComparison.Ordinal))
        {
            throw new ReplicaFault("manifest_hash_mismatch", 409);
        }

        if (version.State == StatePublished) throw new ReplicaFault("immutable_version", 409);
        VerifyVersionIntegrityForActivation(conn, tx, versionKey, version);

        var newRevision = checked(headRevision + 1);
        if (newRevision > MaxSafeInteger)
        {
            throw new ReplicaFault("revision_overflow", 409);
        }

        var now = NowUtcIso();
        MarkVersionPublished(conn, tx, versionKey, newRevision, now);
        UpsertHead(conn, tx, actor, envelope.ProjectRef, payload.SourceId, payload.WorkflowId, newRevision, payload.SourceRevision, payload.ManifestHash, now);

        var accepted = CreateReceipt(envelope, payload.SourceId, payload.WorkflowId, payload.SourceRevision, requestDigest, newRevision, null);

        SaveOperationReceipt(conn, tx, actor, envelope.ProjectRef, envelope.OperationId, envelope.Command, requestDigest, StatusAccepted, accepted);
        tx.Commit();
        return accepted;
    }

    private static void VerifyVersionIntegrityForActivation(
        SqliteConnection conn,
        SqliteTransaction tx,
        VersionKey versionKey,
        VersionRecord version)
    {
        var manifestNode = JsonNode.Parse(version.ManifestJson);
        if (manifestNode is not JsonObject || !string.Equals(ReplicaHash.Digest(manifestNode), version.ManifestHash, StringComparison.Ordinal))
        {
            throw new ReplicaFault("corrupt_content", 409);
        }

        var files = LoadAllFiles(conn, tx, versionKey);
        if (files.Count != version.FileCount)
        {
            throw new ReplicaFault("corrupt_content", 409);
        }

        long totalBytes = 0;
        for (var i = 0; i < files.Count; i++)
        {
            var file = files[i];
            totalBytes += file.Size;
            VerifyAndAssembleFile(conn, tx, versionKey, file, faultStatus: 409);
        }

        if (totalBytes != version.TotalBytes)
        {
            throw new ReplicaFault("corrupt_content", 409);
        }
    }

    private static byte[] VerifyAndAssembleFile(
        SqliteConnection conn,
        SqliteTransaction tx,
        VersionKey versionKey,
        ManifestFileEntry file,
        int faultStatus)
    {
        var chunks = LoadFileChunks(conn, tx, versionKey, file.Path);
        if (file.Size == 0)
        {
            if (chunks.Count != 0)
            {
                throw new ReplicaFault("corrupt_content", faultStatus);
            }

            var emptyHash = ReplicaHash.Bytes(Array.Empty<byte>());
            if (!string.Equals(emptyHash, file.Sha256, StringComparison.Ordinal))
            {
                throw new ReplicaFault("file_hash_mismatch", faultStatus);
            }

            return Array.Empty<byte>();
        }

        var expectedChunkCount = ComputeChunkCount(file.Size);
        if (chunks.Count < expectedChunkCount)
        {
            throw new ReplicaFault("missing_chunks", faultStatus);
        }

        if (chunks.Count > expectedChunkCount)
        {
            throw new ReplicaFault("corrupt_content", faultStatus);
        }

        var assembled = new byte[file.Size];
        var offset = 0;
        for (var i = 0; i < expectedChunkCount; i++)
        {
            var chunk = chunks[i];
            if (chunk.Index != i)
            {
                throw new ReplicaFault("missing_chunks", faultStatus);
            }

            var expectedLen = ComputeExpectedChunkLength(file.Size, i, expectedChunkCount);
            if (chunk.Content.Length != expectedLen)
            {
                throw new ReplicaFault("corrupt_content", faultStatus);
            }

            var actualChunkHash = ReplicaHash.Bytes(chunk.Content);
            if (!string.Equals(actualChunkHash, chunk.ChunkHash, StringComparison.Ordinal))
            {
                throw new ReplicaFault("corrupt_content", faultStatus);
            }

            Buffer.BlockCopy(chunk.Content, 0, assembled, offset, chunk.Content.Length);
            offset += chunk.Content.Length;
        }

        if (offset != file.Size)
        {
            throw new ReplicaFault("corrupt_content", faultStatus);
        }

        var actualFileHash = ReplicaHash.Bytes(assembled);
        if (!string.Equals(actualFileHash, file.Sha256, StringComparison.Ordinal))
        {
            throw new ReplicaFault("file_hash_mismatch", faultStatus);
        }

        return assembled;
    }

    private static JsonNode? TryReplayOperation(
        SqliteConnection conn,
        SqliteTransaction tx,
        string owner,
        ProjectRef projectRef,
        string operationId,
        string requestDigest)
    {
        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = """
            SELECT request_digest, receipt_json
            FROM source_replica_operations
            WHERE owner = $owner
              AND store_id = $store_id
              AND project_id = $project_id
              AND operation_id = $operation_id
            LIMIT 1;
            """;
        cmd.Parameters.AddWithValue("$owner", owner);
        cmd.Parameters.AddWithValue("$store_id", projectRef.StoreId);
        cmd.Parameters.AddWithValue("$project_id", projectRef.ProjectId);
        cmd.Parameters.AddWithValue("$operation_id", operationId);

        using var reader = cmd.ExecuteReader();
        if (!reader.Read())
        {
            return null;
        }

        var storedDigest = reader.GetString(0);
        var receiptJson = reader.GetString(1);
        if (!string.Equals(storedDigest, requestDigest, StringComparison.Ordinal))
        {
            throw new ReplicaFault("operation_payload_conflict", 409);
        }

        return JsonNode.Parse(receiptJson) ?? throw new ReplicaFault("corrupt_receipt", 500);
    }

    private static JsonObject CreateReceipt(
        CommandEnvelope envelope,
        string sourceId,
        string workflowId,
        string sourceRevision,
        string digest, long currentRevision, string? error)
    {
        return new JsonObject
        {
            ["project_ref"] = CreateProjectRefNode(envelope.ProjectRef),
            ["command"] = envelope.Command,
            ["operation_id"] = envelope.OperationId,
            ["source_id"] = sourceId,
            ["workflow_id"] = workflowId,
            ["source_revision"] = sourceRevision,
            ["accepted"] = error is null,
            ["request_digest"] = digest,
            ["error"] = error,
            ["expected_revision"] = envelope.ExpectedRevision,
            ["revision"] = currentRevision
        };
    }

    private static void SaveOperationReceipt(
        SqliteConnection conn,
        SqliteTransaction tx,
        string owner,
        ProjectRef projectRef,
        string operationId,
        string command,
        string requestDigest,
        string status,
        JsonObject receipt)
    {
        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = """
            INSERT INTO source_replica_operations
                (owner, store_id, project_id, operation_id, command, request_digest, status, receipt_json, created_at)
            VALUES
                ($owner, $store_id, $project_id, $operation_id, $command, $request_digest, $status, $receipt_json, $created_at);
            """;
        cmd.Parameters.AddWithValue("$owner", owner);
        cmd.Parameters.AddWithValue("$store_id", projectRef.StoreId);
        cmd.Parameters.AddWithValue("$project_id", projectRef.ProjectId);
        cmd.Parameters.AddWithValue("$operation_id", operationId);
        cmd.Parameters.AddWithValue("$command", command);
        cmd.Parameters.AddWithValue("$request_digest", requestDigest);
        cmd.Parameters.AddWithValue("$status", status);
        cmd.Parameters.AddWithValue("$receipt_json", ReplicaHash.Canonical(receipt));
        cmd.Parameters.AddWithValue("$created_at", NowUtcIso());
        cmd.ExecuteNonQuery();
    }

    private static long LoadHeadRevision(
        SqliteConnection conn,
        SqliteTransaction tx,
        string owner,
        ProjectRef projectRef,
        string sourceId,
        string workflowId)
    {
        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = """
            SELECT revision
            FROM source_replica_heads
            WHERE owner = $owner
              AND store_id = $store_id
              AND project_id = $project_id
              AND source_id = $source_id
              AND workflow_id = $workflow_id
            LIMIT 1;
            """;
        cmd.Parameters.AddWithValue("$owner", owner);
        cmd.Parameters.AddWithValue("$store_id", projectRef.StoreId);
        cmd.Parameters.AddWithValue("$project_id", projectRef.ProjectId);
        cmd.Parameters.AddWithValue("$source_id", sourceId);
        cmd.Parameters.AddWithValue("$workflow_id", workflowId);

        var result = cmd.ExecuteScalar();
        if (result is null || result is DBNull)
        {
            return 0;
        }

        return Convert.ToInt64(result);
    }

    private static VersionRecord? LoadVersion(SqliteConnection conn, SqliteTransaction tx, VersionKey key)
    {
        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = """
            SELECT manifest_hash, manifest_json, manifest_bytes, file_count, total_bytes,
                   workflow_title, workflow_status, state, board_revision
            FROM source_replica_versions
            WHERE owner = $owner
              AND store_id = $store_id
              AND project_id = $project_id
              AND source_id = $source_id
              AND workflow_id = $workflow_id
              AND source_revision = $source_revision
            LIMIT 1;
            """;
        BindVersionKey(cmd, key);

        using var reader = cmd.ExecuteReader();
        if (!reader.Read())
        {
            return null;
        }

        return new VersionRecord(
            reader.GetString(0),
            reader.GetString(1),
            reader.GetInt32(2),
            reader.GetInt32(3),
            reader.GetInt64(4),
            reader.GetString(5),
            reader.GetString(6),
            reader.GetString(7),
            reader.IsDBNull(8) ? null : reader.GetInt64(8));
    }

    private static void InsertVersion(
        SqliteConnection conn,
        SqliteTransaction tx,
        VersionKey key,
        ParsedBeginPayload payload,
        string now)
    {
        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = """
            INSERT INTO source_replica_versions
                (owner, store_id, project_id, source_id, workflow_id, source_revision,
                 manifest_hash, manifest_json, manifest_bytes, file_count, total_bytes,
                 workflow_title, workflow_status, state, board_revision, created_at, published_at)
            VALUES
                ($owner, $store_id, $project_id, $source_id, $workflow_id, $source_revision,
                 $manifest_hash, $manifest_json, $manifest_bytes, $file_count, $total_bytes,
                 $workflow_title, $workflow_status, $state, NULL, $created_at, NULL);
            """;
        BindVersionKey(cmd, key);
        cmd.Parameters.AddWithValue("$manifest_hash", payload.ManifestHash);
        cmd.Parameters.AddWithValue("$manifest_json", payload.CanonicalManifest);
        cmd.Parameters.AddWithValue("$manifest_bytes", payload.ManifestBytes);
        cmd.Parameters.AddWithValue("$file_count", payload.Files.Length);
        cmd.Parameters.AddWithValue("$total_bytes", payload.TotalBytes);
        cmd.Parameters.AddWithValue("$workflow_title", payload.WorkflowTitle);
        cmd.Parameters.AddWithValue("$workflow_status", payload.WorkflowStatus);
        cmd.Parameters.AddWithValue("$state", StateStaging);
        cmd.Parameters.AddWithValue("$created_at", now);
        cmd.ExecuteNonQuery();
    }

    private static void InsertFiles(
        SqliteConnection conn,
        SqliteTransaction tx,
        VersionKey key,
        ManifestFileEntry[] files)
    {
        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = """
            INSERT INTO source_replica_files
                (owner, store_id, project_id, source_id, workflow_id, source_revision,
                 file_index, path, mode, size, sha256, record_json)
            VALUES
                ($owner, $store_id, $project_id, $source_id, $workflow_id, $source_revision,
                 $file_index, $path, $mode, $size, $sha256, $record_json);
            """;
        BindVersionKey(cmd, key);
        var pIndex = cmd.Parameters.Add("$file_index", SqliteType.Integer);
        var pPath = cmd.Parameters.Add("$path", SqliteType.Text);
        var pMode = cmd.Parameters.Add("$mode", SqliteType.Text);
        var pSize = cmd.Parameters.Add("$size", SqliteType.Integer);
        var pSha = cmd.Parameters.Add("$sha256", SqliteType.Text);
        var pRecord = cmd.Parameters.Add("$record_json", SqliteType.Text);

        for (var i = 0; i < files.Length; i++)
        {
            var file = files[i];
            pIndex.Value = file.FileIndex;
            pPath.Value = file.Path;
            pMode.Value = file.Mode;
            pSize.Value = file.Size;
            pSha.Value = file.Sha256;
            pRecord.Value = file.RecordJson;
            cmd.ExecuteNonQuery();
        }
    }

    private static long? LoadFileSize(SqliteConnection conn, SqliteTransaction tx, VersionKey key, string path)
    {
        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = """
            SELECT size
            FROM source_replica_files
            WHERE owner = $owner
              AND store_id = $store_id
              AND project_id = $project_id
              AND source_id = $source_id
              AND workflow_id = $workflow_id
              AND source_revision = $source_revision
              AND path = $path
            LIMIT 1;
            """;
        BindVersionKey(cmd, key);
        cmd.Parameters.AddWithValue("$path", path);
        var result = cmd.ExecuteScalar();
        if (result is null || result is DBNull)
        {
            return null;
        }

        return Convert.ToInt64(result);
    }

    private static (string ChunkHash, byte[] Content)? LoadChunk(
        SqliteConnection conn,
        SqliteTransaction tx,
        VersionKey key,
        string path,
        int index)
    {
        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = """
            SELECT chunk_hash, content
            FROM source_replica_chunks
            WHERE owner = $owner
              AND store_id = $store_id
              AND project_id = $project_id
              AND source_id = $source_id
              AND workflow_id = $workflow_id
              AND source_revision = $source_revision
              AND path = $path
              AND chunk_index = $chunk_index
            LIMIT 1;
            """;
        BindVersionKey(cmd, key);
        cmd.Parameters.AddWithValue("$path", path);
        cmd.Parameters.AddWithValue("$chunk_index", index);

        using var reader = cmd.ExecuteReader();
        if (!reader.Read())
        {
            return null;
        }

        return (reader.GetString(0), reader.GetFieldValue<byte[]>(1));
    }

    private static void InsertChunk(
        SqliteConnection conn,
        SqliteTransaction tx,
        VersionKey key,
        ChunkWriteItem chunk)
    {
        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = """
            INSERT INTO source_replica_chunks
                (owner, store_id, project_id, source_id, workflow_id, source_revision,
                 path, chunk_index, chunk_hash, size, content)
            VALUES
                ($owner, $store_id, $project_id, $source_id, $workflow_id, $source_revision,
                 $path, $chunk_index, $chunk_hash, $size, $content);
            """;
        BindVersionKey(cmd, key);
        cmd.Parameters.AddWithValue("$path", chunk.Path);
        cmd.Parameters.AddWithValue("$chunk_index", chunk.Index);
        cmd.Parameters.AddWithValue("$chunk_hash", chunk.ChunkHash);
        cmd.Parameters.AddWithValue("$size", chunk.RawBytes.Length);
        cmd.Parameters.Add("$content", SqliteType.Blob).Value = chunk.RawBytes;
        cmd.ExecuteNonQuery();
    }

    private static List<ManifestFileEntry> LoadAllFiles(SqliteConnection conn, SqliteTransaction tx, VersionKey key)
    {
        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = """
            SELECT file_index, path, mode, size, sha256, record_json
            FROM source_replica_files
            WHERE owner = $owner
              AND store_id = $store_id
              AND project_id = $project_id
              AND source_id = $source_id
              AND workflow_id = $workflow_id
              AND source_revision = $source_revision
            ORDER BY file_index ASC;
            """;
        BindVersionKey(cmd, key);

        var result = new List<ManifestFileEntry>();
        using var reader = cmd.ExecuteReader();
        while (reader.Read())
        {
            result.Add(new ManifestFileEntry(
                reader.GetInt32(0),
                reader.GetString(1),
                reader.GetString(2),
                reader.GetInt64(3),
                reader.GetString(4),
                reader.GetString(5)));
        }

        return result;
    }

    private static List<(int Index, string ChunkHash, byte[] Content)> LoadFileChunks(
        SqliteConnection conn,
        SqliteTransaction tx,
        VersionKey key,
        string path)
    {
        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = """
            SELECT chunk_index, chunk_hash, content
            FROM source_replica_chunks
            WHERE owner = $owner
              AND store_id = $store_id
              AND project_id = $project_id
              AND source_id = $source_id
              AND workflow_id = $workflow_id
              AND source_revision = $source_revision
              AND path = $path
            ORDER BY chunk_index ASC;
            """;
        BindVersionKey(cmd, key);
        cmd.Parameters.AddWithValue("$path", path);

        var result = new List<(int Index, string ChunkHash, byte[] Content)>();
        using var reader = cmd.ExecuteReader();
        while (reader.Read())
        {
            result.Add((reader.GetInt32(0), reader.GetString(1), reader.GetFieldValue<byte[]>(2)));
        }

        return result;
    }

    private static void MarkVersionPublished(
        SqliteConnection conn,
        SqliteTransaction tx,
        VersionKey key,
        long boardRevision,
        string now)
    {
        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = """
            UPDATE source_replica_versions
            SET state = $state,
                board_revision = $board_revision,
                published_at = COALESCE(published_at, $published_at)
            WHERE owner = $owner
              AND store_id = $store_id
              AND project_id = $project_id
              AND source_id = $source_id
              AND workflow_id = $workflow_id
              AND source_revision = $source_revision;
            """;
        BindVersionKey(cmd, key);
        cmd.Parameters.AddWithValue("$state", StatePublished);
        cmd.Parameters.AddWithValue("$board_revision", boardRevision);
        cmd.Parameters.AddWithValue("$published_at", now);
        cmd.ExecuteNonQuery();
    }

    private static void UpsertHead(
        SqliteConnection conn,
        SqliteTransaction tx,
        string owner,
        ProjectRef projectRef,
        string sourceId,
        string workflowId,
        long revision,
        string sourceRevision,
        string manifestHash,
        string now)
    {
        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = """
            INSERT INTO source_replica_heads
                (owner, store_id, project_id, source_id, workflow_id, revision, current_source_revision, current_manifest_hash, updated_at)
            VALUES
                ($owner, $store_id, $project_id, $source_id, $workflow_id, $revision, $current_source_revision, $current_manifest_hash, $updated_at)
            ON CONFLICT(owner, store_id, project_id, source_id, workflow_id) DO UPDATE SET
                revision = excluded.revision,
                current_source_revision = excluded.current_source_revision,
                current_manifest_hash = excluded.current_manifest_hash,
                updated_at = excluded.updated_at;
            """;
        cmd.Parameters.AddWithValue("$owner", owner);
        cmd.Parameters.AddWithValue("$store_id", projectRef.StoreId);
        cmd.Parameters.AddWithValue("$project_id", projectRef.ProjectId);
        cmd.Parameters.AddWithValue("$source_id", sourceId);
        cmd.Parameters.AddWithValue("$workflow_id", workflowId);
        cmd.Parameters.AddWithValue("$revision", revision);
        cmd.Parameters.AddWithValue("$current_source_revision", sourceRevision);
        cmd.Parameters.AddWithValue("$current_manifest_hash", manifestHash);
        cmd.Parameters.AddWithValue("$updated_at", now);
        cmd.ExecuteNonQuery();
    }

    private static void BindVersionKey(SqliteCommand cmd, VersionKey key)
    {
        cmd.Parameters.AddWithValue("$owner", key.Owner);
        cmd.Parameters.AddWithValue("$store_id", key.StoreId);
        cmd.Parameters.AddWithValue("$project_id", key.ProjectId);
        cmd.Parameters.AddWithValue("$source_id", key.SourceId);
        cmd.Parameters.AddWithValue("$workflow_id", key.WorkflowId);
        cmd.Parameters.AddWithValue("$source_revision", key.SourceRevision);
    }
}
