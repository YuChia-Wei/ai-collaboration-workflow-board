#nullable enable
using System;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.Data.Sqlite;
using SourceReplica.Domains;

namespace WorkflowBoard.Sqlite;

public sealed partial class SqliteSourceReplica : SqliteRepository, SourceReplica.Applications.ISourceReplica
{
    private const string ContractVersion = "workflow-board/source-replica/1";
    private const string SchemaVersion = "1.0";
    private const string ExpectedStoreId = "local";
    private const string ExpectedNamespace = "personal";

    private const int MaxRequestBytes = 300_000;
    private const int MaxManifestBytes = 240_000;
    private const int MaxChunkBytes = 49_152;
    private const int MaxChunkBatchCount = 32;
    private const int MaxChunkReadRefs = 32;
    private const long MaxFileBytes = 16_777_216;
    private const long MaxVersionBytes = 33_554_432;
    private const int MaxFilesPerVersion = 1_000;
    private const int MaxPageLimit = 50;
    private const int MaxBoardResponseBytes = 260_000;
    private const int MaxListResponseBytes = 260_000;
    private const int MinBatchReadResponseBytes = 70_000;
    private const int MaxBatchReadResponseBytes = 300_000;
    private const long MaxSafeInteger = 9_007_199_254_740_991L;
    private const int MaxIdLength = 160;
    private const int MaxJsonDepth = 64;
    private const int MaxCursorLength = 4_096;

    private const string StateStaging = "staging";
    private const string StatePublished = "published";
    private const string StatusAccepted = "accepted";
    private const string StatusRejected = "rejected";
    private const string StatusUnknown = "unknown";
    private const string CursorSecretMetaKey = "cursor_secret";

    public SqliteSourceReplica(BoardDatabase database) : base(database)
    {
    }

    public static void Initialize(BoardDatabase db)
    {
        using var conn = db.Open();
        using var tx = conn.BeginTransaction(deferred: false);

        using (var cmd = conn.CreateCommand())
        {
            cmd.Transaction = tx;
            cmd.CommandText = """
                CREATE TABLE IF NOT EXISTS source_replica_meta (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS source_replica_heads (
                    owner TEXT NOT NULL,
                    store_id TEXT NOT NULL,
                    project_id TEXT NOT NULL,
                    source_id TEXT NOT NULL,
                    workflow_id TEXT NOT NULL,
                    revision INTEGER NOT NULL,
                    current_source_revision TEXT NOT NULL,
                    current_manifest_hash TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    PRIMARY KEY (owner, store_id, project_id, source_id, workflow_id)
                );

                CREATE TABLE IF NOT EXISTS source_replica_versions (
                    owner TEXT NOT NULL,
                    store_id TEXT NOT NULL,
                    project_id TEXT NOT NULL,
                    source_id TEXT NOT NULL,
                    workflow_id TEXT NOT NULL,
                    source_revision TEXT NOT NULL,
                    manifest_hash TEXT NOT NULL,
                    manifest_json TEXT NOT NULL,
                    manifest_bytes INTEGER NOT NULL,
                    file_count INTEGER NOT NULL,
                    total_bytes INTEGER NOT NULL,
                    workflow_title TEXT NOT NULL,
                    workflow_status TEXT NOT NULL,
                    state TEXT NOT NULL,
                    board_revision INTEGER NULL,
                    created_at TEXT NOT NULL,
                    published_at TEXT NULL,
                    PRIMARY KEY (owner, store_id, project_id, source_id, workflow_id, source_revision)
                );

                CREATE TABLE IF NOT EXISTS source_replica_files (
                    owner TEXT NOT NULL,
                    store_id TEXT NOT NULL,
                    project_id TEXT NOT NULL,
                    source_id TEXT NOT NULL,
                    workflow_id TEXT NOT NULL,
                    source_revision TEXT NOT NULL,
                    file_index INTEGER NOT NULL,
                    path TEXT NOT NULL,
                    mode TEXT NOT NULL,
                    size INTEGER NOT NULL,
                    sha256 TEXT NOT NULL,
                    record_json TEXT NOT NULL,
                    PRIMARY KEY (owner, store_id, project_id, source_id, workflow_id, source_revision, path),
                    UNIQUE (owner, store_id, project_id, source_id, workflow_id, source_revision, file_index)
                );

                CREATE TABLE IF NOT EXISTS source_replica_chunks (
                    owner TEXT NOT NULL,
                    store_id TEXT NOT NULL,
                    project_id TEXT NOT NULL,
                    source_id TEXT NOT NULL,
                    workflow_id TEXT NOT NULL,
                    source_revision TEXT NOT NULL,
                    path TEXT NOT NULL,
                    chunk_index INTEGER NOT NULL,
                    chunk_hash TEXT NOT NULL,
                    size INTEGER NOT NULL,
                    content BLOB NOT NULL,
                    PRIMARY KEY (owner, store_id, project_id, source_id, workflow_id, source_revision, path, chunk_index)
                );

                CREATE TABLE IF NOT EXISTS source_replica_operations (
                    owner TEXT NOT NULL,
                    store_id TEXT NOT NULL,
                    project_id TEXT NOT NULL,
                    operation_id TEXT NOT NULL,
                    command TEXT NOT NULL,
                    request_digest TEXT NOT NULL,
                    status TEXT NOT NULL,
                    receipt_json TEXT NOT NULL,
                    created_at TEXT NOT NULL,
                    PRIMARY KEY (owner, store_id, project_id, operation_id)
                );
                """;
            cmd.ExecuteNonQuery();
        }

        EnsureCursorSecret(conn, tx);
        tx.Commit();
    }

    public JsonNode Execute(JsonElement envelope, bool writing, SourceReplica.Applications.ReplicaAccess access)
    {
        if (!access.CanRead || string.IsNullOrWhiteSpace(access.Owner) || access.Actor["binding_id"] is null)
        {
            throw new ReplicaFault("unauthorized", 401);
        }

        if (envelope.ValueKind != JsonValueKind.Object)
        {
            throw new ReplicaFault("invalid_envelope", 400);
        }

        var envelopeNode = ConvertStrictObject(envelope, 0);
        var canonicalEnvelope = ReplicaHash.Canonical(envelopeNode);
        if (Encoding.UTF8.GetByteCount(canonicalEnvelope) > MaxRequestBytes)
        {
            throw new ReplicaFault("request_too_large", 413);
        }

        if (writing)
        {
            var commandEnvelope = ParseCommandEnvelope(envelopeNode);
            if (!access.CanPlan) throw new ReplicaFault("plan_required", 403);
            var requestDigest = ReplicaHash.Digest(new JsonObject {
                ["purpose"] = ContractVersion,
                ["authority"] = new JsonObject { ["owner_id"] = access.Owner, ["actor"] = access.Actor.DeepClone() },
                ["command"] = envelopeNode.DeepClone()
            });
            return ExecuteCommand(commandEnvelope, requestDigest, access.Owner);
        }
        else
        {
            var queryEnvelope = ParseQueryEnvelope(envelopeNode);
            return ExecuteQuery(queryEnvelope, access.Owner, access.CanPlan);
        }
    }

    private static void EnsureCursorSecret(SqliteConnection conn, SqliteTransaction tx)
    {
        var secretBytes = RandomNumberGenerator.GetBytes(32);
        var secretHex = Convert.ToHexString(secretBytes).ToLowerInvariant();
        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = "INSERT OR IGNORE INTO source_replica_meta (key, value) VALUES ($key, $value);";
        cmd.Parameters.AddWithValue("$key", CursorSecretMetaKey);
        cmd.Parameters.AddWithValue("$value", secretHex);
        cmd.ExecuteNonQuery();
    }

    private static byte[] LoadCursorSecret(SqliteConnection conn, SqliteTransaction tx)
    {
        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = "SELECT value FROM source_replica_meta WHERE key = $key LIMIT 1;";
        cmd.Parameters.AddWithValue("$key", CursorSecretMetaKey);
        var result = cmd.ExecuteScalar() as string;
        if (string.IsNullOrEmpty(result))
        {
            throw new ReplicaFault("service_uninitialized", 500);
        }

        return Convert.FromHexString(result);
    }

    private static void EnsureProjectExists(SqliteConnection conn, SqliteTransaction tx, ProjectRef projectRef)
    {
        if (!string.Equals(projectRef.Namespace, ExpectedNamespace, StringComparison.Ordinal))
        {
            throw new ReplicaFault("invalid_namespace", 400);
        }

        if (!string.Equals(projectRef.StoreId, ExpectedStoreId, StringComparison.Ordinal))
        {
            throw new ReplicaFault("store_not_found", 404);
        }

        if (!Guid.TryParse(projectRef.ProjectId, out _))
        {
            throw new ReplicaFault("project_not_found", 404);
        }

        using var cmd = conn.CreateCommand();
        cmd.Transaction = tx;
        cmd.CommandText = "SELECT 1 FROM products WHERE id = $id LIMIT 1;";
        cmd.Parameters.AddWithValue("$id", projectRef.ProjectId);
        var exists = cmd.ExecuteScalar();
        if (exists is null || exists is DBNull)
        {
            throw new ReplicaFault("project_not_found", 404);
        }
    }

    private static JsonObject CreateProjectRefNode(ProjectRef projectRef)
    {
        return new JsonObject
        {
            ["store_id"] = projectRef.StoreId,
            ["namespace"] = projectRef.Namespace,
            ["project_id"] = projectRef.ProjectId
        };
    }

    private static string NowUtcIso()
    {
        return DateTimeOffset.UtcNow.ToString("O");
    }

    private static int ComputeChunkCount(long fileSize)
    {
        if (fileSize <= 0)
        {
            return 0;
        }

        return (int)((fileSize + MaxChunkBytes - 1) / MaxChunkBytes);
    }

    private static int ComputeExpectedChunkLength(long fileSize, int chunkIndex, int chunkCount)
    {
        if (chunkIndex < chunkCount - 1)
        {
            return MaxChunkBytes;
        }

        return (int)(fileSize - (long)chunkIndex * MaxChunkBytes);
    }

    private sealed record ProjectRef(string StoreId, string Namespace, string ProjectId);

    private sealed record CommandEnvelope(
        ProjectRef ProjectRef,
        string Command,
        JsonObject Payload,
        string OperationId,
        long ExpectedRevision);

    private sealed record QueryEnvelope(
        ProjectRef ProjectRef,
        string Query,
        JsonObject Payload);

    private sealed record VersionKey(
        string Owner,
        string StoreId,
        string ProjectId,
        string SourceId,
        string WorkflowId,
        string SourceRevision);

    private sealed record ManifestFileEntry(
        int FileIndex,
        string Path,
        string Mode,
        long Size,
        string Sha256,
        string RecordJson);

    private sealed record ParsedBeginPayload(
        string SourceId,
        string WorkflowId,
        string SourceRevision,
        string ManifestHash,
        string CanonicalManifest,
        int ManifestBytes,
        string WorkflowTitle,
        string WorkflowStatus,
        long TotalBytes,
        ManifestFileEntry[] Files);

    private sealed record ChunkWriteItem(
        string Path,
        int Index,
        byte[] RawBytes,
        string ChunkHash);

    private sealed record ParsedChunkPutPayload(
        string SourceId,
        string WorkflowId,
        string SourceRevision,
        ChunkWriteItem[] Chunks);

    private sealed record ParsedActivatePayload(
        string SourceId,
        string WorkflowId,
        string SourceRevision,
        string ManifestHash);

    private sealed record ChunkRef(string Path, int Index);

    private sealed record VersionRecord(
        string ManifestHash,
        string ManifestJson,
        int ManifestBytes,
        int FileCount,
        long TotalBytes,
        string WorkflowTitle,
        string WorkflowStatus,
        string State,
        long? BoardRevision);
}
