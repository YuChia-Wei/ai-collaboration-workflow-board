using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace SourceArchive.Files;

public sealed class FixedCatalogFault : Exception
{
    public string Code { get; }
    public int Status { get; }

    public FixedCatalogFault(string code, int status)
        : this(code, status, code)
    {
    }

    public FixedCatalogFault(string code, int status, string? message)
        : base(string.IsNullOrWhiteSpace(message) ? code : message)
    {
        Code = code;
        Status = status;
    }
}

public class FixedSourceCatalog
{
    private const int DefaultLimit = 50;
    private const int MaxLimit = 100;
    private const string Sha256Prefix = "sha256:";
    private static readonly UTF8Encoding StrictUtf8 = new(encoderShouldEmitUTF8Identifier: false, throwOnInvalidBytes: true);

    private readonly string? _directory;

    public FixedSourceCatalog(string? directory)
    {
        _directory = string.IsNullOrWhiteSpace(directory) ? null : directory.Trim();
    }

    public JsonObject Status()
    {
        CatalogLoadResult loaded = TryLoadActiveSnapshot();
        if (loaded.Snapshot is null)
        {
            return new JsonObject
            {
                ["available"] = false,
                ["configured"] = loaded.Configured,
                ["state"] = loaded.State,
                ["reason"] = loaded.Reason,
                ["projection_available"] = false,
                ["raw_fallback"] = false,
                ["dataset"] = loaded.Dataset,
                ["source_commit"] = null,
                ["manifest_hash"] = loaded.ManifestHash,
                ["sources"] = new JsonArray(),
                ["workflow_count"] = null,
                ["document_count"] = null
            };
        }

        CatalogSnapshot snap = loaded.Snapshot;
        JsonArray sources = new();
        foreach (string src in snap.Sources)
        {
            sources.Add(src);
        }

        return new JsonObject
        {
            ["available"] = true,
            ["configured"] = true,
            ["state"] = snap.Workflows.Count == 0 ? "empty" : "ready",
            ["projection_available"] = snap.ProjectionAvailable,
            ["raw_fallback"] = snap.RawFallback,
            ["dataset"] = snap.Dataset,
            ["source_commit"] = snap.SourceCommit,
            ["manifest_hash"] = snap.ManifestHash,
            ["sources"] = sources,
            ["workflow_count"] = snap.Workflows.Count,
            ["document_count"] = snap.DocumentCount
        };
    }

    public JsonObject List(string? q, string? status, string? kind, string? skill, string? source, int offset, int limit)
    {
        CatalogSnapshot snap = RequireActiveSnapshot();

        int effectiveOffset = offset < 0 ? 0 : offset;
        int effectiveLimit = limit <= 0 ? DefaultLimit : Math.Min(limit, MaxLimit);

        string? queryText = NormalizeFilter(q);
        string? statusFilter = NormalizeFilter(status);
        string? kindFilter = NormalizeFilter(kind);
        string? skillFilter = NormalizeFilter(skill);
        string? sourceFilter = NormalizeFilter(source);

        List<WorkflowRecord> matched = new();
        foreach (WorkflowRecord wf in snap.Workflows)
        {
            if (MatchesFilters(wf, queryText, statusFilter, kindFilter, skillFilter, sourceFilter))
            {
                matched.Add(wf);
            }
        }

        int total = matched.Count;
        JsonArray items = new();
        int end = Math.Min(effectiveOffset + effectiveLimit, total);
        for (int i = effectiveOffset; i < end; i++)
        {
            items.Add(BuildListItem(matched[i], snap));
        }

        return new JsonObject
        {
            ["dataset"] = snap.Dataset,
            ["source_commit"] = snap.SourceCommit,
            ["manifest_hash"] = snap.ManifestHash,
            ["available"] = true,
            ["projection_available"] = snap.ProjectionAvailable,
            ["raw_fallback"] = snap.RawFallback,
            ["total"] = total,
            ["catalog_total"] = snap.Workflows.Count,
            ["offset"] = effectiveOffset,
            ["limit"] = effectiveLimit,
            ["has_more"] = effectiveOffset + items.Count < total,
            ["facets"] = BuildFacets(snap.Workflows),
            ["items"] = items
        };
    }

    public JsonObject Detail(string dataset, string source, string workflow)
    {
        ValidateDatasetSegment(dataset);
        CatalogSnapshot snap = RequirePinnedSnapshot(dataset);
        WorkflowRecord wf = RequireWorkflow(snap, source, workflow);
        return BuildDetail(wf, snap);
    }

    public JsonObject Document(string dataset, string source, string workflow, string doc, int revision, string hash)
    {
        ValidateDatasetSegment(dataset);
        CatalogSnapshot snap = RequirePinnedSnapshot(dataset);
        WorkflowRecord wf = RequireWorkflow(snap, source, workflow);

        if (string.IsNullOrEmpty(doc) || !wf.DocumentsById.TryGetValue(doc, out DocumentRecord? docRecord))
        {
            throw new FixedCatalogFault("document_not_found", 404, "Document not found.");
        }

        RevisionRecord? revRecord = docRecord.Revisions.FirstOrDefault(r => r.Revision == revision);
        if (revRecord is null)
        {
            throw new FixedCatalogFault("document_not_found", 404, "Document revision not found.");
        }

        if (!TryNormalizeHash(hash, requirePrefix: false, out string requestedHex))
        {
            if (docRecord.BinaryReference && string.IsNullOrEmpty(revRecord.NormalizedHex) && string.IsNullOrEmpty(hash))
            {
                throw new FixedCatalogFault("binary_reference", 415, "Document is an external binary reference.");
            }

            throw new FixedCatalogFault("document_not_found", 404, "Document hash does not match.");
        }

        if (string.IsNullOrEmpty(revRecord.NormalizedHex) || !FixedTimeEqualsAscii(requestedHex, revRecord.NormalizedHex))
        {
            throw new FixedCatalogFault("document_not_found", 404, "Document hash does not match.");
        }

        if (docRecord.BinaryReference)
        {
            throw new FixedCatalogFault("binary_reference", 415, "Document is an external binary reference.");
        }

        string blobsDir = CombineContained(snap.DatasetDir, "blobs");
        string blobPath = CombineContained(blobsDir, revRecord.NormalizedHex);
        if (!File.Exists(blobPath))
        {
            throw new FixedCatalogFault("raw_content_missing", 422, "Raw document content is missing.");
        }

        byte[] rawBytes;
        try
        {
            rawBytes = File.ReadAllBytes(blobPath);
        }
        catch (IOException ex)
        {
            throw new FixedCatalogFault("catalog_unavailable", 503, ex.Message);
        }

        string actualHex = ComputeSha256Hex(rawBytes);
        if (!FixedTimeEqualsAscii(actualHex, revRecord.NormalizedHex))
        {
            throw new FixedCatalogFault("digest_mismatch", 503, "Raw document digest mismatch.");
        }

        bool isUtf8 = true;
        string? textContent = null;
        try
        {
            textContent = StrictUtf8.GetString(rawBytes);
        }
        catch (DecoderFallbackException)
        {
            isUtf8 = false;
        }

        JsonObject result = CloneObject(docRecord.Raw);
        result.Remove("revisions");
        foreach (KeyValuePair<string, JsonNode?> kv in revRecord.Raw)
        {
            result[kv.Key] = kv.Value?.DeepClone();
        }

        result["dataset"] = snap.Dataset;
        result["source_commit"] = snap.SourceCommit;
        result["manifest_hash"] = snap.ManifestHash;
        result["source"] = wf.SourceRepo;
        result["workflow"] = wf.Id;
        result["id"] = docRecord.Id;
        result["doc_id"] = docRecord.Id;
        result["name"] = docRecord.Name;
        result["source_path"] = docRecord.SourcePath;
        result["binary_reference"] = false;
        result["revision"] = revRecord.Revision;
        result["hash"] = Sha256Prefix + revRecord.NormalizedHex;
        result["byte_length"] = rawBytes.Length;
        result["is_utf8"] = isUtf8;
        result["content"] = textContent;
        result["content_base64"] = Convert.ToBase64String(rawBytes);
        return result;
    }

    private CatalogSnapshot RequireActiveSnapshot()
    {
        CatalogLoadResult loaded = TryLoadActiveSnapshot();
        if (loaded.Snapshot is null)
        {
            throw new FixedCatalogFault("catalog_unavailable", 503, loaded.Reason);
        }

        return loaded.Snapshot;
    }

    private CatalogSnapshot RequirePinnedSnapshot(string dataset)
    {
        CatalogSnapshot snap = RequireActiveSnapshot();
        if (!string.Equals(snap.Dataset, dataset, StringComparison.Ordinal))
        {
            throw new FixedCatalogFault("dataset_not_found", 404, "Requested dataset is not active.");
        }

        return snap;
    }

    private static WorkflowRecord RequireWorkflow(CatalogSnapshot snap, string source, string workflow)
    {
        if (string.IsNullOrEmpty(workflow))
        {
            throw new FixedCatalogFault("workflow_not_found", 404, "Workflow not found.");
        }

        string src = source ?? string.Empty;
        if (!snap.WorkflowsByKey.TryGetValue((src, workflow), out WorkflowRecord? wf))
        {
            throw new FixedCatalogFault("workflow_not_found", 404, "Workflow not found.");
        }

        return wf;
    }

    private CatalogLoadResult TryLoadActiveSnapshot()
    {
        if (_directory is null)
        {
            return CatalogLoadResult.Unavailable(configured: false, state: "unconfigured", reason: "unconfigured");
        }

        string rootDir = Path.GetFullPath(_directory);
        if (!Directory.Exists(rootDir))
        {
            return CatalogLoadResult.Unavailable(configured: true, state: "missing", reason: "directory_missing");
        }

        string activePath = CombineContained(rootDir, "active.json");
        if (!File.Exists(activePath))
        {
            return CatalogLoadResult.Unavailable(configured: true, state: "missing", reason: "active_manifest_missing");
        }

        JsonObject activeObj = ParseJsonObjectFile(activePath, "Invalid active.json.");
        string? dataset = GetString(activeObj, "dataset");
        string? manifestHash = GetString(activeObj, "manifest_hash");

        if (dataset is null || !IsLowerHex(dataset, 40))
        {
            throw new FixedCatalogFault("catalog_corrupt", 503, "Invalid active dataset identifier.");
        }

        if (!TryNormalizeHash(manifestHash, requirePrefix: true, out string expectedManifestHex))
        {
            throw new FixedCatalogFault("catalog_corrupt", 503, "Invalid active manifest_hash.");
        }

        string datasetsDir = CombineContained(rootDir, "datasets");
        string datasetDir = CombineContained(datasetsDir, dataset);
        string catalogPath = CombineContained(datasetDir, "catalog.json");

        if (!File.Exists(catalogPath))
        {
            return CatalogLoadResult.Unavailable(
                configured: true,
                state: "missing",
                reason: "catalog_missing",
                dataset: dataset,
                manifestHash: Sha256Prefix + expectedManifestHex);
        }

        byte[] catalogBytes;
        try
        {
            catalogBytes = File.ReadAllBytes(catalogPath);
        }
        catch (IOException ex)
        {
            throw new FixedCatalogFault("catalog_unavailable", 503, ex.Message);
        }

        string actualManifestHex = ComputeSha256Hex(catalogBytes);
        if (!FixedTimeEqualsAscii(actualManifestHex, expectedManifestHex))
        {
            throw new FixedCatalogFault("digest_mismatch", 503, "Catalog digest does not match active manifest_hash.");
        }

        JsonObject catalogObj = ParseJsonObjectBytes(catalogBytes, "Invalid catalog.json.");
        string? sourceCommit = GetString(catalogObj, "source_commit");
        if (string.IsNullOrEmpty(sourceCommit) || !string.Equals(sourceCommit, dataset, StringComparison.Ordinal))
        {
            throw new FixedCatalogFault("commit_mismatch", 503, "Catalog source_commit does not match active dataset.");
        }

        if (!catalogObj.TryGetPropertyValue("workflows", out JsonNode? workflowsNode) || workflowsNode is not JsonObject workflowsObj)
        {
            throw new FixedCatalogFault("catalog_corrupt", 503, "Catalog workflows map is missing or invalid.");
        }

        List<WorkflowRecord> workflows = new();
        Dictionary<(string Source, string Id), WorkflowRecord> byKey = new();
        HashSet<(string Source, string Path)> uniquePaths = new();
        SortedSet<string> sources = new(StringComparer.Ordinal);
        int actualDocCount = 0;

        foreach (KeyValuePair<string, JsonNode?> entry in workflowsObj)
        {
            if (entry.Value is not JsonObject wfObj)
            {
                throw new FixedCatalogFault("catalog_corrupt", 503, "Workflow entry must be an object.");
            }

            WorkflowRecord wf = ParseWorkflow(entry.Key, wfObj, sourceCommit);
            if (!byKey.TryAdd((wf.SourceRepo, wf.Id), wf))
            {
                throw new FixedCatalogFault("catalog_corrupt", 503, "Duplicate workflow identifier in source.");
            }

            if (!string.IsNullOrEmpty(wf.SourcePath) && !uniquePaths.Add((wf.SourceRepo, wf.SourcePath)))
            {
                throw new FixedCatalogFault("catalog_corrupt", 503, "Duplicate workflow source path.");
            }

            if (!string.IsNullOrEmpty(wf.SourceRepo))
            {
                sources.Add(wf.SourceRepo);
            }

            actualDocCount += wf.DocumentCount;
            workflows.Add(wf);
        }

        workflows.Sort((a, b) =>
        {
            int cmp = StringComparer.Ordinal.Compare(a.SourceRepo, b.SourceRepo);
            return cmp != 0 ? cmp : StringComparer.Ordinal.Compare(a.Id, b.Id);
        });

        bool projectionAvailable = true;
        if (TryGetBool(catalogObj, "projection_available", out bool explicitAvailable) && !explicitAvailable)
        {
            projectionAvailable = false;
        }

        if (TryGetBool(catalogObj, "projection_missing", out bool explicitMissing) && explicitMissing)
        {
            projectionAvailable = false;
        }

        if (TryGetInt(catalogObj, "workflow_count", out int declaredWfCount) && declaredWfCount != workflows.Count)
        {
            projectionAvailable = false;
        }

        if (TryGetInt(catalogObj, "document_count", out int declaredDocCount) && declaredDocCount != actualDocCount)
        {
            projectionAvailable = false;
        }

        CatalogSnapshot snapshot = new(
            Dataset: dataset,
            SourceCommit: sourceCommit,
            ManifestHash: Sha256Prefix + expectedManifestHex,
            DatasetDir: datasetDir,
            ProjectionAvailable: projectionAvailable,
            RawFallback: !projectionAvailable,
            DocumentCount: actualDocCount,
            Sources: sources.ToList(),
            Workflows: workflows,
            WorkflowsByKey: byKey);

        return CatalogLoadResult.Available(snapshot);
    }

    private static WorkflowRecord ParseWorkflow(string mapKey, JsonObject wfObj, string expectedCommit)
    {
        string id = GetString(wfObj, "id") ?? mapKey;
        if (string.IsNullOrWhiteSpace(id))
        {
            throw new FixedCatalogFault("catalog_corrupt", 503, "Workflow id is required.");
        }

        string sourceRepo = string.Empty;
        string sourcePath = string.Empty;
        if (wfObj.TryGetPropertyValue("source", out JsonNode? sourceNode) && sourceNode is JsonObject sourceObj)
        {
            sourceRepo = GetString(sourceObj, "repo") ?? string.Empty;
            sourcePath = GetString(sourceObj, "path") ?? string.Empty;
            string? wfCommit = GetString(sourceObj, "commit");
            if (!string.IsNullOrEmpty(wfCommit) && !string.Equals(wfCommit, expectedCommit, StringComparison.Ordinal))
            {
                throw new FixedCatalogFault("commit_mismatch", 503, "Workflow source commit mismatch.");
            }
        }

        string? title = GetString(wfObj, "title");
        string? goal = GetString(wfObj, "goal");
        string? workflowKind = GetString(wfObj, "workflow_kind");
        string? ownerSkill = GetString(wfObj, "owner_skill");
        string? status = GetString(wfObj, "status");
        string? mappedStatus = GetString(wfObj, "mapped_status");

        Dictionary<string, DocumentRecord> docsById = new(StringComparer.Ordinal);
        int docCount = 0;
        if (wfObj.TryGetPropertyValue("documents", out JsonNode? docsNode) && docsNode is not null)
        {
            if (docsNode is not JsonObject docsObj)
            {
                throw new FixedCatalogFault("catalog_corrupt", 503, "Workflow documents must be an object.");
            }

            foreach (KeyValuePair<string, JsonNode?> docEntry in docsObj)
            {
                if (docEntry.Value is not JsonObject docObj)
                {
                    throw new FixedCatalogFault("catalog_corrupt", 503, "Document entry must be an object.");
                }

                DocumentRecord docRec = ParseDocument(docEntry.Key, docObj);
                docsById[docEntry.Key] = docRec;
                docsById[docRec.Id] = docRec;
                docCount++;
            }
        }

        JsonArray? rawWorkItems = wfObj.TryGetPropertyValue("work_items", out JsonNode? wiNode) && wiNode is JsonArray wiArr
            ? wiArr
            : null;
        JsonArray? normalizedWorkItems = NormalizeWorkItems(rawWorkItems, out int recognizedWorkItemCount);
        var tasks = DeclaredTasks(wfObj)
            .GroupBy(task => GetString(task, "task_id") ?? GetString(task, "id") ?? GetString(task, "key"))
            .SelectMany(group => group.Key is null ? group.AsEnumerable()
                : group.OrderByDescending(IsCanonicalTaskPath).Take(1))
            .ToArray();
        JsonNode? resolvedNextAction = ResolveNextAction(wfObj, normalizedWorkItems, tasks, docsById.Values);
        if (wfObj.ContainsKey("steps") || wfObj.ContainsKey("tasks"))
            wfObj["task_count"] = tasks.Length;

        bool wfProjectionMissing =
            (TryGetBool(wfObj, "projection_missing", out bool pm) && pm) ||
            (TryGetBool(wfObj, "projection_available", out bool pa) && !pa) ||
            (docCount > 0 && IsProjectionEmpty(wfObj, title, goal, workflowKind, ownerSkill, status, normalizedWorkItems, resolvedNextAction));

        string searchBlob = BuildSearchBlob(id, title, goal, workflowKind, ownerSkill, status, sourceRepo, sourcePath, normalizedWorkItems, wfObj, docsById.Values);

        return new WorkflowRecord(
            Id: id,
            Title: title,
            Goal: goal,
            WorkflowKind: workflowKind,
            OwnerSkill: ownerSkill,
            Status: status,
            MappedStatus: mappedStatus,
            SourceRepo: sourceRepo,
            SourcePath: sourcePath,
            DocumentCount: docCount,
            WorkItemCount: recognizedWorkItemCount,
            ProjectionMissing: wfProjectionMissing,
            SearchBlob: searchBlob,
            NormalizedWorkItems: normalizedWorkItems,
            ResolvedNextAction: resolvedNextAction,
            DocumentsById: docsById,
            Raw: wfObj);
    }

    private static DocumentRecord ParseDocument(string docKey, JsonObject docObj)
    {
        string docId = GetString(docObj, "id") ?? docKey;
        string? name = GetString(docObj, "name");
        string? sourcePath = GetString(docObj, "source_path");
        bool binaryRef = TryGetBool(docObj, "binary_reference", out bool br) && br;

        List<RevisionRecord> revisions = new();
        if (docObj.TryGetPropertyValue("revisions", out JsonNode? revNode) && revNode is not null)
        {
            if (revNode is not JsonArray revArr)
            {
                throw new FixedCatalogFault("catalog_corrupt", 503, "Document revisions must be an array.");
            }

            foreach (JsonNode? item in revArr)
            {
                if (item is not JsonObject revObj || !TryGetInt(revObj, "revision", out int revNum))
                {
                    throw new FixedCatalogFault("catalog_corrupt", 503, "Invalid document revision entry.");
                }

                string? rawHash = GetString(revObj, "hash");
                string normalizedHex = string.Empty;
                if (!string.IsNullOrEmpty(rawHash))
                {
                    if (!TryNormalizeHash(rawHash, requirePrefix: false, out normalizedHex))
                    {
                        throw new FixedCatalogFault("catalog_corrupt", 503, "Invalid revision hash format.");
                    }
                }
                else if (!binaryRef)
                {
                    throw new FixedCatalogFault("catalog_corrupt", 503, "Non-binary revision missing hash.");
                }

                revisions.Add(new RevisionRecord(revNum, normalizedHex, revObj));
            }
        }

        return new DocumentRecord(docId, name, sourcePath, binaryRef, revisions, docObj);
    }

    private static JsonArray? NormalizeWorkItems(JsonArray? rawItems, out int recognizedCount)
    {
        recognizedCount = 0;
        if (rawItems is null)
        {
            return null;
        }

        List<JsonNode?> deduped = new();
        Dictionary<string, int> indexById = new(StringComparer.Ordinal);

        foreach (JsonNode? item in rawItems)
        {
            if (item is JsonObject obj)
            {
                string? itemId = GetString(obj, "id");
                if (!string.IsNullOrWhiteSpace(itemId))
                {
                    if (indexById.TryGetValue(itemId, out int existingIndex))
                    {
                        if (deduped[existingIndex] is JsonObject existingObj &&
                            IsCanonicalTaskPath(obj) &&
                            !IsCanonicalTaskPath(existingObj))
                        {
                            deduped[existingIndex] = obj.DeepClone();
                        }

                        continue;
                    }

                    indexById[itemId] = deduped.Count;
                    deduped.Add(obj.DeepClone());
                    continue;
                }
            }

            deduped.Add(item?.DeepClone());
        }

        JsonArray result = new();
        foreach (JsonNode? item in deduped)
        {
            result.Add(item);
            if (IsRecognizedWorkItem(item))
            {
                recognizedCount++;
            }
        }

        return result;
    }

    private static bool IsCanonicalTaskPath(JsonObject item)
    {
        string? path = GetString(item, "path") ?? GetString(item, "source_path");
        if (string.IsNullOrEmpty(path))
        {
            return false;
        }

        string normalized = path.Replace('\\', '/');
        return normalized.Contains("/tasks/", StringComparison.Ordinal) ||
               normalized.StartsWith("tasks/", StringComparison.Ordinal);
    }

    private static bool IsRecognizedWorkItem(JsonNode? item)
    {
        if (item is JsonValue jv && jv.TryGetValue(out string? s))
        {
            return !string.IsNullOrWhiteSpace(s);
        }

        if (item is JsonObject obj)
        {
            if (TryGetBool(obj, "unresolved", out bool unresolved) && unresolved)
            {
                return false;
            }

            if (TryGetBool(obj, "recognized", out bool recognized) && !recognized)
            {
                return false;
            }

            return !string.IsNullOrWhiteSpace(GetString(obj, "id")) ||
                   !string.IsNullOrWhiteSpace(GetString(obj, "task_id")) ||
                   !string.IsNullOrWhiteSpace(GetString(obj, "key")) ||
                   !string.IsNullOrWhiteSpace(GetString(obj, "title"));
        }

        return false;
    }

    private static IEnumerable<JsonObject> DeclaredTasks(JsonObject workflow)
    {
        foreach (var key in new[] { "steps", "tasks" })
        {
            if (workflow[key] is JsonObject map)
            {
                foreach (var (id, value) in map)
                {
                    if (value is not JsonObject task) continue;
                    var copy = CloneObject(task);
                    copy["id"] ??= GetString(task, "task_id") ?? id;
                    if (IsRecognizedWorkItem(copy)) yield return copy;
                }
            }
            else if (workflow[key] is JsonArray array)
            {
                foreach (var task in array.OfType<JsonObject>().Where(IsRecognizedWorkItem)) yield return task;
            }
        }
    }

    private static JsonNode? ResolveNextAction(JsonObject workflow, JsonArray? workItems,
        IEnumerable<JsonObject> tasks, IEnumerable<DocumentRecord> documents)
    {
        if (workflow["handoffs"] is JsonArray handoffs)
        {
            foreach (var handoff in handoffs)
                if (IsAction(handoff)) return handoff!.DeepClone();
        }

        // Saved projections can carry a preselected source action and its original rank.
        const int handoffRank = 0, activeTaskRank = 1, documentRank = 2, otherTaskRank = 3;
        JsonNode? selected = null;
        int bestRank = int.MaxValue;
        void Offer(JsonNode? candidate, int rank, string? path, string? documentId)
        {
            if (rank >= bestRank || !IsAction(candidate)) return;
            var action = candidate is JsonObject obj ? CloneObject(obj)
                : new JsonObject { ["action"] = candidate!.DeepClone() };
            if (path is not null) action["source_path"] ??= path;
            if (documentId is not null) action["document_id"] ??= documentId;
            selected = action;
            bestRank = rank;
        }

        foreach (var doc in documents)
        {
            bool handoff = GetString(doc.Raw, "category") == "handoff" ||
                doc.Name?.Contains("handoff", StringComparison.OrdinalIgnoreCase) == true;
            Offer(doc.Raw["next_action"] ?? doc.Raw["next_step"],
                handoff ? handoffRank : documentRank, doc.SourcePath, doc.Id);
        }

        var explicitItems = workItems?.OfType<JsonObject>().Where(IsRecognizedWorkItem) ?? [];
        foreach (var task in tasks.Concat(explicitItems))
        {
            var status = GetString(task, "status");
            Offer(task["next_action"] ?? task["next_step"], IsInProgressStatus(status) ? activeTaskRank : otherTaskRank,
                GetString(task, "source_path") ?? GetString(task, "path"), GetString(task, "source_document_id"));
        }

        var saved = workflow["next_action"];
        var savedRank = saved is JsonObject projected && TryGetInt(projected, "priority", out int priority)
            && priority is >= handoffRank and <= otherTaskRank ? priority : documentRank;
        if (savedRank < bestRank && IsAction(saved))
        {
            selected = saved!.DeepClone();
            bestRank = savedRank;
        }
        var active = explicitItems.FirstOrDefault(t => IsInProgressStatus(GetString(t, "status")));
        if (active is not null && bestRank > activeTaskRank) return WorkItemAction(active);
        if (selected is not null) return selected;

        var item = explicitItems.FirstOrDefault(t => !IsTerminalStatus(GetString(t, "status")));
        return item is null ? null : WorkItemAction(item);
    }

    private static JsonObject WorkItemAction(JsonObject item)
    {
        JsonObject fallback = new();
        foreach (var key in new[] { "id", "task_id", "key", "title", "status", "path", "source_path" })
            CopyIfPresent(item, fallback, key);
        return fallback;
    }

    private static bool IsAction(JsonNode? node) => node is JsonObject { Count: > 0 } ||
        (node is JsonValue value && value.TryGetValue<string>(out var text) && !string.IsNullOrWhiteSpace(text));

    private static void CopyIfPresent(JsonObject source, JsonObject target, string key)
    {
        if (source.TryGetPropertyValue(key, out JsonNode? value))
        {
            target[key] = value?.DeepClone();
        }
    }

    private static bool IsInProgressStatus(string? status)
    {
        if (string.IsNullOrWhiteSpace(status))
        {
            return false;
        }

        return status.Equals("in_progress", StringComparison.OrdinalIgnoreCase) ||
               status.Equals("active", StringComparison.OrdinalIgnoreCase) ||
               status.Equals("doing", StringComparison.OrdinalIgnoreCase);
    }

    private static bool IsTerminalStatus(string? status)
    {
        if (string.IsNullOrWhiteSpace(status))
        {
            return false;
        }

        return status.Equals("done", StringComparison.OrdinalIgnoreCase) ||
               status.Equals("completed", StringComparison.OrdinalIgnoreCase) ||
               status.Equals("closed", StringComparison.OrdinalIgnoreCase) ||
               status.Equals("deferred", StringComparison.OrdinalIgnoreCase);
    }

    private static bool IsProjectionEmpty(
        JsonObject wfObj,
        string? title,
        string? goal,
        string? kind,
        string? skill,
        string? status,
        JsonArray? workItems,
        JsonNode? nextAction)
    {
        bool hasSteps = wfObj.TryGetPropertyValue("steps", out JsonNode? stepsNode) &&
                        stepsNode is JsonObject stepsObj &&
                        stepsObj.Count > 0;
        bool hasWorkItems = workItems is not null && workItems.Count > 0;

        return string.IsNullOrWhiteSpace(title) &&
               string.IsNullOrWhiteSpace(goal) &&
               string.IsNullOrWhiteSpace(kind) &&
               string.IsNullOrWhiteSpace(skill) &&
               string.IsNullOrWhiteSpace(status) &&
               !hasSteps &&
               !hasWorkItems &&
               nextAction is null;
    }

    private static JsonObject BuildListItem(WorkflowRecord wf, CatalogSnapshot snap)
    {
        JsonObject obj = CloneObject(wf.Raw);
        obj.Remove("documents");
        obj["id"] = wf.Id;
        obj["status"] = wf.Status;
        if (wf.NormalizedWorkItems is not null)
        {
            obj["work_items"] = wf.NormalizedWorkItems.DeepClone();
        }

        if (wf.ResolvedNextAction is not null)
        {
            obj["next_action"] = wf.ResolvedNextAction.DeepClone();
        }

        obj["document_count"] = wf.DocumentCount;
        obj["work_item_count"] = wf.WorkItemCount;
        obj["projection_missing"] = !snap.ProjectionAvailable || wf.ProjectionMissing;
        return obj;
    }

    private static JsonObject BuildDetail(WorkflowRecord wf, CatalogSnapshot snap)
    {
        JsonObject obj = CloneObject(wf.Raw);
        obj["dataset"] = snap.Dataset;
        obj["source_commit"] = snap.SourceCommit;
        obj["manifest_hash"] = snap.ManifestHash;
        obj["id"] = wf.Id;
        obj["status"] = wf.Status;
        if (wf.NormalizedWorkItems is not null)
        {
            obj["work_items"] = wf.NormalizedWorkItems.DeepClone();
        }

        if (wf.ResolvedNextAction is not null)
        {
            obj["next_action"] = wf.ResolvedNextAction.DeepClone();
        }

        obj["document_count"] = wf.DocumentCount;
        obj["work_item_count"] = wf.WorkItemCount;
        bool projectionMissing = !snap.ProjectionAvailable || wf.ProjectionMissing;
        obj["projection_missing"] = projectionMissing;
        obj["raw_fallback"] = snap.RawFallback || wf.ProjectionMissing;
        return obj;
    }

    private static bool MatchesFilters(
        WorkflowRecord wf,
        string? queryText,
        string? statusFilter,
        string? kindFilter,
        string? skillFilter,
        string? sourceFilter)
    {
        if (statusFilter is not null && !MatchesStatus(wf, statusFilter))
        {
            return false;
        }

        if (kindFilter is not null && !MatchesNullableField(wf.WorkflowKind, kindFilter))
        {
            return false;
        }

        if (skillFilter is not null && !MatchesNullableField(wf.OwnerSkill, skillFilter))
        {
            return false;
        }

        if (sourceFilter is not null && !string.Equals(wf.SourceRepo, sourceFilter, StringComparison.OrdinalIgnoreCase))
        {
            return false;
        }

        if (queryText is not null && !wf.SearchBlob.Contains(queryText, StringComparison.OrdinalIgnoreCase))
        {
            return false;
        }

        return true;
    }

    private static bool MatchesStatus(WorkflowRecord wf, string filter)
    {
        if (filter.Equals("unrecorded", StringComparison.OrdinalIgnoreCase))
        {
            return string.IsNullOrWhiteSpace(wf.Status) ||
                   wf.Status.Equals("unrecorded", StringComparison.OrdinalIgnoreCase);
        }

        if (!string.IsNullOrWhiteSpace(wf.Status) && wf.Status.Equals(filter, StringComparison.OrdinalIgnoreCase))
        {
            return true;
        }

        if (!string.IsNullOrWhiteSpace(wf.MappedStatus) && wf.MappedStatus.Equals(filter, StringComparison.OrdinalIgnoreCase))
        {
            return true;
        }

        string? mapped = MapStatusBucket(wf.Status);
        return mapped is not null && mapped.Equals(filter, StringComparison.OrdinalIgnoreCase);
    }

    private static string? MapStatusBucket(string? status)
    {
        if (string.IsNullOrWhiteSpace(status))
        {
            return "unrecorded";
        }

        if (status.Equals("done", StringComparison.OrdinalIgnoreCase) ||
            status.Equals("completed", StringComparison.OrdinalIgnoreCase))
        {
            return "source_completed";
        }

        if (IsInProgressStatus(status))
        {
            return "in_progress";
        }

        return null;
    }

    private static bool MatchesNullableField(string? value, string filter)
    {
        if (filter.Equals("unrecorded", StringComparison.OrdinalIgnoreCase))
        {
            return string.IsNullOrWhiteSpace(value);
        }

        return !string.IsNullOrWhiteSpace(value) && value.Equals(filter, StringComparison.OrdinalIgnoreCase);
    }

    private static JsonObject BuildFacets(List<WorkflowRecord> workflows)
    {
        SortedDictionary<string, int> statusCounts = new(StringComparer.Ordinal);
        SortedDictionary<string, int> kindCounts = new(StringComparer.Ordinal);
        SortedDictionary<string, int> skillCounts = new(StringComparer.Ordinal);
        SortedDictionary<string, int> sourceCounts = new(StringComparer.Ordinal);

        foreach (WorkflowRecord wf in workflows)
        {
            IncrementFacet(statusCounts, string.IsNullOrWhiteSpace(wf.Status) ? "unrecorded" : wf.Status);
            IncrementFacet(kindCounts, string.IsNullOrWhiteSpace(wf.WorkflowKind) ? "unrecorded" : wf.WorkflowKind);
            IncrementFacet(skillCounts, string.IsNullOrWhiteSpace(wf.OwnerSkill) ? "unrecorded" : wf.OwnerSkill);
            if (!string.IsNullOrWhiteSpace(wf.SourceRepo))
            {
                IncrementFacet(sourceCounts, wf.SourceRepo);
            }
        }

        return new JsonObject
        {
            ["status"] = ToFacetObject(statusCounts),
            ["workflow_kind"] = ToFacetObject(kindCounts),
            ["owner_skill"] = ToFacetObject(skillCounts),
            ["source"] = ToFacetObject(sourceCounts)
        };
    }

    private static void IncrementFacet(SortedDictionary<string, int> counts, string key)
    {
        counts[key] = counts.TryGetValue(key, out int current) ? current + 1 : 1;
    }

    private static JsonObject ToFacetObject(SortedDictionary<string, int> counts)
    {
        JsonObject obj = new();
        foreach (KeyValuePair<string, int> kv in counts)
        {
            obj[kv.Key] = kv.Value;
        }

        return obj;
    }

    private static string BuildSearchBlob(
        string id,
        string? title,
        string? goal,
        string? kind,
        string? skill,
        string? status,
        string sourceRepo,
        string sourcePath,
        JsonArray? workItems,
        JsonObject raw,
        IEnumerable<DocumentRecord> docs)
    {
        StringBuilder sb = new();
        AppendText(sb, id);
        AppendText(sb, title);
        AppendText(sb, goal);
        AppendText(sb, kind);
        AppendText(sb, skill);
        AppendText(sb, status);
        AppendText(sb, sourceRepo);
        AppendText(sb, sourcePath);
        AppendJsonText(sb, workItems);
        AppendJsonText(sb, raw["steps"]);
        AppendJsonText(sb, raw["tasks"]);
        if (raw.TryGetPropertyValue("referenced_work_items", out JsonNode? refNode))
        {
            AppendJsonText(sb, refNode);
        }

        if (raw.TryGetPropertyValue("handoffs", out JsonNode? handoffsNode))
        {
            AppendJsonText(sb, handoffsNode);
        }

        if (raw.TryGetPropertyValue("next_action", out JsonNode? nextNode))
        {
            AppendJsonText(sb, nextNode);
        }

        foreach (DocumentRecord doc in docs)
        {
            AppendText(sb, doc.Id);
            AppendText(sb, doc.Name);
            AppendText(sb, doc.SourcePath);
        }

        return sb.ToString();
    }

    private static void AppendText(StringBuilder sb, string? text)
    {
        if (!string.IsNullOrWhiteSpace(text))
        {
            sb.Append(text).Append('\n');
        }
    }

    private static void AppendJsonText(StringBuilder sb, JsonNode? node)
    {
        if (node is null)
        {
            return;
        }

        if (node is JsonValue jv && jv.TryGetValue(out string? s))
        {
            AppendText(sb, s);
            return;
        }

        if (node is JsonArray arr)
        {
            foreach (JsonNode? item in arr)
            {
                AppendJsonText(sb, item);
            }

            return;
        }

        if (node is JsonObject obj)
        {
            foreach (KeyValuePair<string, JsonNode?> kv in obj)
            {
                AppendJsonText(sb, kv.Value);
            }
        }
    }

    private static void ValidateDatasetSegment(string? dataset)
    {
        if (dataset is null || !IsLowerHex(dataset, 40))
        {
            throw new FixedCatalogFault("invalid_dataset", 400, "Dataset must be 40 lowercase hex characters.");
        }
    }

    private static bool IsLowerHex(string value, int expectedLength)
    {
        if (value.Length != expectedLength)
        {
            return false;
        }

        for (int i = 0; i < value.Length; i++)
        {
            char c = value[i];
            bool valid = (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f');
            if (!valid)
            {
                return false;
            }
        }

        return true;
    }

    private static bool TryNormalizeHash(string? value, bool requirePrefix, out string hex)
    {
        hex = string.Empty;
        if (string.IsNullOrEmpty(value))
        {
            return false;
        }

        string candidate;
        if (value.StartsWith(Sha256Prefix, StringComparison.Ordinal))
        {
            candidate = value.Substring(Sha256Prefix.Length);
        }
        else if (requirePrefix)
        {
            return false;
        }
        else
        {
            candidate = value;
        }

        if (!IsLowerHex(candidate, 64))
        {
            return false;
        }

        hex = candidate;
        return true;
    }

    private static string ComputeSha256Hex(byte[] bytes)
    {
        return Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();
    }

    private static bool FixedTimeEqualsAscii(string a, string b)
    {
        if (a.Length != b.Length)
        {
            return false;
        }

        return CryptographicOperations.FixedTimeEquals(Encoding.ASCII.GetBytes(a), Encoding.ASCII.GetBytes(b));
    }

    private static string CombineContained(string baseDir, string segment)
    {
        string fullBase = Path.GetFullPath(baseDir);
        string prefix = fullBase.EndsWith(Path.DirectorySeparatorChar)
            ? fullBase
            : fullBase + Path.DirectorySeparatorChar;
        string combined = Path.GetFullPath(Path.Combine(fullBase, segment));
        StringComparison cmp = OperatingSystem.IsWindows()
            ? StringComparison.OrdinalIgnoreCase
            : StringComparison.Ordinal;

        if (!combined.StartsWith(prefix, cmp))
        {
            throw new FixedCatalogFault("invalid_dataset", 400, "Path escapes catalog root.");
        }

        return combined;
    }

    private static JsonObject ParseJsonObjectFile(string path, string errorMessage)
    {
        try
        {
            byte[] bytes = File.ReadAllBytes(path);
            return ParseJsonObjectBytes(bytes, errorMessage);
        }
        catch (FixedCatalogFault)
        {
            throw;
        }
        catch (IOException ex)
        {
            throw new FixedCatalogFault("catalog_unavailable", 503, ex.Message);
        }
    }

    private static JsonObject ParseJsonObjectBytes(byte[] bytes, string errorMessage)
    {
        try
        {
            JsonNode? node = JsonNode.Parse(bytes.AsSpan());
            if (node is not JsonObject obj)
            {
                throw new FixedCatalogFault("catalog_corrupt", 503, errorMessage);
            }

            return obj;
        }
        catch (JsonException)
        {
            throw new FixedCatalogFault("catalog_corrupt", 503, errorMessage);
        }
    }

    private static JsonObject CloneObject(JsonObject obj)
    {
        return (JsonObject)obj.DeepClone();
    }

    private static string? NormalizeFilter(string? value)
    {
        return string.IsNullOrWhiteSpace(value) ? null : value.Trim();
    }

    private static string? GetString(JsonObject obj, string key)
    {
        if (!obj.TryGetPropertyValue(key, out JsonNode? node) || node is not JsonValue jv)
        {
            return null;
        }

        return jv.TryGetValue(out string? s) ? s : null;
    }

    private static bool TryGetInt(JsonObject obj, string key, out int value)
    {
        value = 0;
        if (!obj.TryGetPropertyValue(key, out JsonNode? node) || node is not JsonValue jv)
        {
            return false;
        }

        return jv.TryGetValue(out value);
    }

    private static bool TryGetBool(JsonObject obj, string key, out bool value)
    {
        value = false;
        if (!obj.TryGetPropertyValue(key, out JsonNode? node) || node is not JsonValue jv)
        {
            return false;
        }

        return jv.TryGetValue(out value);
    }

    private sealed record CatalogLoadResult(
        CatalogSnapshot? Snapshot,
        bool Configured,
        string State,
        string Reason,
        string? Dataset,
        string? ManifestHash)
    {
        public static CatalogLoadResult Available(CatalogSnapshot snapshot) =>
            new(snapshot, true, snapshot.Workflows.Count == 0 ? "empty" : "ready", string.Empty, snapshot.Dataset, snapshot.ManifestHash);

        public static CatalogLoadResult Unavailable(bool configured, string state, string reason, string? dataset = null, string? manifestHash = null) =>
            new(null, configured, state, reason, dataset, manifestHash);
    }

    private sealed record CatalogSnapshot(
        string Dataset,
        string SourceCommit,
        string ManifestHash,
        string DatasetDir,
        bool ProjectionAvailable,
        bool RawFallback,
        int DocumentCount,
        List<string> Sources,
        List<WorkflowRecord> Workflows,
        Dictionary<(string Source, string Id), WorkflowRecord> WorkflowsByKey);

    private sealed record WorkflowRecord(
        string Id,
        string? Title,
        string? Goal,
        string? WorkflowKind,
        string? OwnerSkill,
        string? Status,
        string? MappedStatus,
        string SourceRepo,
        string SourcePath,
        int DocumentCount,
        int WorkItemCount,
        bool ProjectionMissing,
        string SearchBlob,
        JsonArray? NormalizedWorkItems,
        JsonNode? ResolvedNextAction,
        Dictionary<string, DocumentRecord> DocumentsById,
        JsonObject Raw);

    private sealed record DocumentRecord(
        string Id,
        string? Name,
        string? SourcePath,
        bool BinaryReference,
        List<RevisionRecord> Revisions,
        JsonObject Raw);

    private sealed record RevisionRecord(
        int Revision,
        string NormalizedHex,
        JsonObject Raw);
}
