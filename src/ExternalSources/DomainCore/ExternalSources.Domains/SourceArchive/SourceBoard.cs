using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using YamlDotNet.Core;
using YamlDotNet.Core.Events;

namespace SourceArchive.Domains;

public static class SourceBoard
{
    public const string ProjectionVersion = "source-board/1";
    public const int MaxFileBytes = 1_048_576;
    public const int MaxTasks = 5_000;
    public const int MaxDisplayChars = 4_000;
    public const int MaxDependencies = 50;
    public const int MaxDependencyChars = 200;
    public const int MaxDiagnostics = 50;
    public const int MaxDiagnosticsBytes = 32_768;
    public const int MaxResponseBytes = 260_000;
    public const int MaxLimit = 50;

    private const int MaxYamlDepth = 64;
    private const int MaxYamlAliases = 100;
    private const int MaxYamlNodes = 20_000;

    private static readonly UTF8Encoding StrictUtf8 = new(encoderShouldEmitUTF8Identifier: false, throwOnInvalidBytes: true);

    private enum SourceTier
    {
        CanonicalTasks = 0,
        InlineWorkflow = 1,
        ManifestFallback = 2
    }

    private sealed record FileCandidate(string Path, string Mode, long? DeclaredSize);

    private sealed record ProjectedCandidate(string Id, SourceTier Tier, JsonObject Card);

    private sealed class DiagnosticCollector
    {
        private readonly JsonArray _items = [];
        private int _totalCount;

        public int TotalCount => _totalCount;
        public JsonArray Items => _items;

        public void Add(string code, string message, string? sourcePath = null, string? selector = null)
        {
            _totalCount++;
            if (_items.Count >= MaxDiagnostics)
            {
                return;
            }

            var entry = new JsonObject
            {
                ["code"] = code,
                ["path"] = sourcePath == "manifest" ? null : sourcePath
            };
            _items.Add(entry);
            var byteCount = Encoding.UTF8.GetByteCount(ReplicaHash.Canonical(_items));
            if (byteCount > MaxDiagnosticsBytes)
            {
                _items.RemoveAt(_items.Count - 1);
            }
        }
    }

    public static JsonObject Project(
        JsonObject manifest,
        IReadOnlyDictionary<string, byte[]> files,
        int offset,
        int limit,
        JsonObject? versionInfo = null)
    {
        ArgumentNullException.ThrowIfNull(manifest);
        ArgumentNullException.ThrowIfNull(files);

        if (offset < 0)
        {
            throw new ReplicaFault("invalid_offset", 400);
        }

        if (limit < 1 || limit > MaxLimit)
        {
            throw new ReplicaFault("invalid_limit", 400);
        }

        var diagnostics = new DiagnosticCollector();
        var canonicalCandidates = new List<ProjectedCandidate>();
        var inlineCandidates = new List<ProjectedCandidate>();
        var fallbackCandidates = new List<ProjectedCandidate>();

        var fileCandidates = CollectFileCandidates(manifest, files, diagnostics);
        foreach (var entry in fileCandidates)
        {
            var inTasksDir = IsCanonicalTaskPath(entry.Path);
            var ext = GetExtensionLower(entry.Path);
            var isStructuredExt = ext is ".json" or ".yaml" or ".yml" or ".md" or ".markdown";

            if (!IsRegularFileMode(entry.Mode))
            {
                if (inTasksDir || isStructuredExt)
                {
                    diagnostics.Add("non_regular_file", $"Non-regular file mode '{entry.Mode}' is not followed.", entry.Path);
                }
                continue;
            }

            if (inTasksDir && !isStructuredExt)
            {
                diagnostics.Add("unsupported_file_type", "Unsupported file extension in tasks/.", entry.Path);
                continue;
            }

            if (!isStructuredExt)
            {
                continue;
            }

            if (!files.TryGetValue(entry.Path, out var rawBytes))
            {
                diagnostics.Add("missing_file_bytes", "Manifest file bytes were not supplied.", entry.Path);
                continue;
            }

            if (entry.DeclaredSize.HasValue && entry.DeclaredSize.Value != rawBytes.Length)
            {
                diagnostics.Add("file_size_mismatch", $"Declared size {entry.DeclaredSize.Value} does not match actual size {rawBytes.Length}.", entry.Path);
                continue;
            }

            if (rawBytes.Length > MaxFileBytes)
            {
                diagnostics.Add("file_too_large", $"File size {rawBytes.Length} exceeds {MaxFileBytes} byte limit.", entry.Path);
                continue;
            }

            string text;
            try
            {
                text = StrictUtf8.GetString(rawBytes);
                if (text.Length > 0 && text[0] == '\uFEFF')
                {
                    text = text[1..];
                }
            }
            catch (DecoderFallbackException)
            {
                diagnostics.Add("invalid_utf8", "File is not valid UTF-8 text.", entry.Path);
                continue;
            }

            var target = inTasksDir ? canonicalCandidates : inlineCandidates;
            var tier = inTasksDir ? SourceTier.CanonicalTasks : SourceTier.InlineWorkflow;

            switch (ext)
            {
                case ".json":
                    ExtractFromJsonFile(entry.Path, text, inTasksDir, tier, target, diagnostics);
                    break;
                case ".yaml":
                case ".yml":
                    ExtractFromYamlFile(entry.Path, text, inTasksDir, tier, target, diagnostics);
                    break;
                case ".md":
                case ".markdown":
                    ExtractFromMarkdownFile(entry.Path, text, inTasksDir, tier, target, diagnostics);
                    break;
            }
        }

        ExtractManifestFallback(manifest, fallbackCandidates, diagnostics);

        var merged = MergeByPrecedence(canonicalCandidates, inlineCandidates, fallbackCandidates, diagnostics);
        if (merged.Count > MaxTasks)
        {
            diagnostics.Add("task_limit_exceeded", $"Projected tasks truncated at {MaxTasks} distinct tasks.");
            merged.RemoveRange(MaxTasks, merged.Count - MaxTasks);
        }

        return BuildPagedResponse(merged, offset, limit, diagnostics, versionInfo);
    }

    private static List<FileCandidate> CollectFileCandidates(
        JsonObject manifest,
        IReadOnlyDictionary<string, byte[]> files,
        DiagnosticCollector diagnostics)
    {
        var result = new List<FileCandidate>();
        if (manifest.TryGetPropertyValue("files", out var filesNode) && filesNode is not null)
        {
            if (filesNode is not JsonArray arr)
            {
                diagnostics.Add("invalid_manifest_files", "manifest.files must be an array.", "manifest", "files");
                return result;
            }

            for (var i = 0; i < arr.Count; i++)
            {
                if (arr[i] is not JsonObject obj)
                {
                    diagnostics.Add("invalid_manifest_file_entry", "Manifest file entry must be an object.", "manifest", $"files[{i}]");
                    continue;
                }

                var path = obj["path"]?.GetValueKind() == JsonValueKind.String ? obj["path"]!.GetValue<string>() : null;
                if (string.IsNullOrEmpty(path))
                {
                    diagnostics.Add("invalid_manifest_file_path", "Manifest file entry missing path.", "manifest", $"files[{i}]");
                    continue;
                }

                var mode = obj["mode"]?.GetValueKind() == JsonValueKind.String ? obj["mode"]!.GetValue<string>() : "100644";
                long? size = null;
                if (obj.TryGetPropertyValue("size", out var sizeNode) && sizeNode is not null)
                {
                    if (TryGetInt64(sizeNode, out var parsedSize))
                    {
                        size = parsedSize;
                    }
                }

                result.Add(new FileCandidate(path, mode, size));
            }

            return result;
        }

        foreach (var path in files.Keys.OrderBy(static k => k, StringComparer.Ordinal))
        {
            result.Add(new FileCandidate(path, "100644", files[path].Length));
        }

        return result;
    }

    private static JsonNode? ParseSourceJson(string text)
    {
        try
        {
            // Validate the entire file before extracting any tasks. JsonObject otherwise
            // discovers duplicate keys lazily, possibly after an earlier task was emitted.
            return JsonNode.Parse(text, documentOptions: new JsonDocumentOptions
            {
                AllowDuplicateProperties = false,
                MaxDepth = 64
            });
        }
        catch (JsonException)
        {
            // Some historical task exports repeat the same value. This compatibility
            // path is local to projection and never changes the archived bytes.
            using var document = JsonDocument.Parse(text, new JsonDocumentOptions { MaxDepth = 64 });
            return ReadHistoricalValue(document.RootElement);
        }
    }

    private static JsonNode? ReadHistoricalValue(JsonElement element)
    {
        switch (element.ValueKind)
        {
            case JsonValueKind.Object:
                var obj = new JsonObject();
                foreach (var property in element.EnumerateObject())
                {
                    var value = ReadHistoricalValue(property.Value);
                    if (!obj.TryAdd(property.Name, value) && !JsonNode.DeepEquals(obj[property.Name], value))
                        throw new JsonException("Conflicting property values.");
                }
                return obj;
            case JsonValueKind.Array:
                var array = new JsonArray();
                foreach (var child in element.EnumerateArray())
                    array.Add(ReadHistoricalValue(child));
                return array;
            case JsonValueKind.Null:
                return null;
            default:
                return JsonValue.Create(element.Clone());
        }
    }

    private static void ExtractFromJsonFile(
        string path,
        string text,
        bool isCanonical,
        SourceTier tier,
        List<ProjectedCandidate> output,
        DiagnosticCollector diagnostics)
    {
        JsonNode? root;
        try
        {
            root = ParseSourceJson(text);
        }
        catch (Exception ex) when (ex is JsonException or ArgumentException)
        {
            diagnostics.Add("malformed_json", "Invalid JSON or conflicting property values.", path);
            return;
        }

        if (root is null)
        {
            if (isCanonical)
            {
                diagnostics.Add("empty_task_definition", "JSON task file is null.", path);
            }
            return;
        }

        if (root is JsonArray rootArr)
        {
            if (isCanonical) ExtractArrayTasks(path, "$", rootArr, tier, output, diagnostics);
            return;
        }

        if (root is not JsonObject rootObj)
        {
            if (isCanonical)
            {
                diagnostics.Add("invalid_task_root", "Task JSON root must be an object or array.", path);
            }
            return;
        }

        ExtractFromStructuredObject(path, rootObj, isCanonical, isFrontmatter: false, tier, output, diagnostics);
    }

    private static void ExtractFromYamlFile(
        string path,
        string text,
        bool isCanonical,
        SourceTier tier,
        List<ProjectedCandidate> output,
        DiagnosticCollector diagnostics)
    {
        JsonNode? root;
        try
        {
            root = ParseBoundedCoreYaml(text);
        }
        catch (Exception ex) when (ex is YamlException or ReplicaFault)
        {
            diagnostics.Add("malformed_yaml", $"Malformed or unsupported YAML: {ex.Message}", path);
            return;
        }

        if (root is null)
        {
            if (isCanonical)
            {
                diagnostics.Add("empty_task_definition", "YAML task file is empty.", path);
            }
            return;
        }

        if (root is JsonArray rootArr)
        {
            if (isCanonical) ExtractArrayTasks(path, "$", rootArr, tier, output, diagnostics);
            return;
        }

        if (root is not JsonObject rootObj)
        {
            if (isCanonical)
            {
                diagnostics.Add("invalid_task_root", "Task YAML root must be a mapping or sequence.", path);
            }
            return;
        }

        ExtractFromStructuredObject(path, rootObj, isCanonical, isFrontmatter: false, tier, output, diagnostics);
    }

    private static void ExtractFromMarkdownFile(
        string path,
        string text,
        bool isCanonical,
        SourceTier tier,
        List<ProjectedCandidate> output,
        DiagnosticCollector diagnostics)
    {
        if (TrySplitFrontmatter(text, out var hasOpeningFence, out var yamlBlock, out var body, out var unterminated))
        {
            JsonNode? frontmatterNode;
            try
            {
                frontmatterNode = ParseBoundedCoreYaml(yamlBlock);
            }
            catch (Exception ex) when (ex is YamlException or ReplicaFault)
            {
                diagnostics.Add("malformed_frontmatter", $"Malformed YAML frontmatter: {ex.Message}", path, "frontmatter");
                return;
            }

            if (frontmatterNode is null)
            {
                if (isCanonical)
                {
                    var fallbackCard = BuildMarkdownBodyCard(path, body);
                    if (fallbackCard is not null)
                    {
                        output.Add(fallbackCard);
                    }
                    else
                    {
                        diagnostics.Add("empty_frontmatter", "Markdown frontmatter is empty.", path, "frontmatter");
                    }
                }
                return;
            }

            if (frontmatterNode is not JsonObject fmObj)
            {
                diagnostics.Add("invalid_frontmatter", "Markdown frontmatter must be a YAML mapping.", path, "frontmatter");
                return;
            }

            var extractedAny = ExtractCollectionFields(path, "frontmatter", fmObj, tier, output, diagnostics);
            if (!extractedAny && (isCanonical || LooksLikeTaskObject(fmObj, isFrontmatter: true)))
            {
                var card = BuildTaskCard(path, "frontmatter", fmObj, fallbackId: null, fallbackTitle: ExtractMarkdownHeading(body), fallbackDescription: TrimBodyOrNull(body), diagnostics);
                output.Add(new ProjectedCandidate(card["id"]!.GetValue<string>(), tier, card));
            }
            return;
        }

        if (hasOpeningFence && unterminated)
        {
            diagnostics.Add("unterminated_frontmatter", "Markdown frontmatter opening delimiter lacks closing '---'.", path, "frontmatter");
            return;
        }

        if (isCanonical)
        {
            var bodyCard = BuildMarkdownBodyCard(path, text);
            if (bodyCard is not null)
            {
                output.Add(bodyCard);
            }
            else
            {
                diagnostics.Add("empty_task_definition", "Markdown task file has no content or frontmatter.", path);
            }
        }
    }

    private static void ExtractFromStructuredObject(
        string path,
        JsonObject rootObj,
        bool isCanonical,
        bool isFrontmatter,
        SourceTier tier,
        List<ProjectedCandidate> output,
        DiagnosticCollector diagnostics)
    {
        var extractedCollection = ExtractCollectionFields(path, "", rootObj, tier, output, diagnostics);
        if (isCanonical)
        {
            if (!extractedCollection || LooksLikeSingleTaskWithSubtasks(rootObj))
            {
                var card = BuildTaskCard(path, "root", rootObj, fallbackId: null, fallbackTitle: null, fallbackDescription: null, diagnostics);
                output.Add(new ProjectedCandidate(card["id"]!.GetValue<string>(), tier, card));
            }
        }
        else if (!extractedCollection && LooksLikeTaskObject(rootObj, isFrontmatter))
        {
            var card = BuildTaskCard(path, "root", rootObj, fallbackId: null, fallbackTitle: null, fallbackDescription: null, diagnostics);
            output.Add(new ProjectedCandidate(card["id"]!.GetValue<string>(), tier, card));
        }
    }

    private static void ExtractManifestFallback(
        JsonObject manifest,
        List<ProjectedCandidate> output,
        DiagnosticCollector diagnostics)
    {
        ExtractNamedTaskContainers("manifest", "", manifest, SourceTier.ManifestFallback, output, diagnostics);
    }

    private static bool ExtractCollectionFields(
        string sourcePath,
        string prefix,
        JsonObject obj,
        SourceTier tier,
        List<ProjectedCandidate> output,
        DiagnosticCollector diagnostics)
    {
        return ExtractNamedTaskContainers(sourcePath, prefix, obj, tier, output, diagnostics);
    }

    private static bool ExtractNamedTaskContainers(
        string sourcePath,
        string prefix,
        JsonObject obj,
        SourceTier tier,
        List<ProjectedCandidate> output,
        DiagnosticCollector diagnostics)
    {
        var found = false;
        string Combine(string suffix) => string.IsNullOrEmpty(prefix) ? suffix : $"{prefix}.{suffix}";

        if (obj.TryGetPropertyValue("tasks", out var tasksNode) && tasksNode is not null)
        {
            found |= ExtractTasksContainer(sourcePath, Combine("tasks"), tasksNode, tier, output, diagnostics);
        }

        if (obj.TryGetPropertyValue("steps", out var stepsNode) && stepsNode is not null)
        {
            found |= ExtractStepsContainer(sourcePath, Combine("steps"), stepsNode, tier, output, diagnostics);
        }

        if (obj.TryGetPropertyValue("metadata", out var metaNode) && metaNode is JsonObject metaObj)
        {
            if (metaObj.TryGetPropertyValue("tasks", out var metaTasks) && metaTasks is not null)
            {
                found |= ExtractTasksContainer(sourcePath, Combine("metadata.tasks"), metaTasks, tier, output, diagnostics);
            }

            if (metaObj.TryGetPropertyValue("steps", out var metaSteps) && metaSteps is not null)
            {
                found |= ExtractStepsContainer(sourcePath, Combine("metadata.steps"), metaSteps, tier, output, diagnostics);
            }
        }

        if (obj.TryGetPropertyValue("workflow", out var wfNode) && wfNode is JsonObject wfObj)
        {
            if (wfObj.TryGetPropertyValue("tasks", out var wfTasks) && wfTasks is not null)
            {
                found |= ExtractTasksContainer(sourcePath, Combine("workflow.tasks"), wfTasks, tier, output, diagnostics);
            }

            if (wfObj.TryGetPropertyValue("steps", out var wfSteps) && wfSteps is not null)
            {
                found |= ExtractStepsContainer(sourcePath, Combine("workflow.steps"), wfSteps, tier, output, diagnostics);
            }

            if (wfObj.TryGetPropertyValue("metadata", out var wfMeta) && wfMeta is JsonObject wfMetaObj)
            {
                if (wfMetaObj.TryGetPropertyValue("tasks", out var wfMetaTasks) && wfMetaTasks is not null)
                {
                    found |= ExtractTasksContainer(sourcePath, Combine("workflow.metadata.tasks"), wfMetaTasks, tier, output, diagnostics);
                }

                if (wfMetaObj.TryGetPropertyValue("steps", out var wfMetaSteps) && wfMetaSteps is not null)
                {
                    found |= ExtractStepsContainer(sourcePath, Combine("workflow.metadata.steps"), wfMetaSteps, tier, output, diagnostics);
                }
            }
        }

        return found;
    }

    private static bool ExtractTasksContainer(
        string sourcePath,
        string selectorBase,
        JsonNode container,
        SourceTier tier,
        List<ProjectedCandidate> output,
        DiagnosticCollector diagnostics)
    {
        if (container is JsonArray arr)
        {
            ExtractArrayTasks(sourcePath, selectorBase, arr, tier, output, diagnostics);
            return true;
        }

        if (container is JsonObject map)
        {
            foreach (var (key, val) in map)
            {
                var itemSelector = $"{selectorBase}.{key}";
                if (val is JsonObject itemObj)
                {
                    var card = BuildTaskCard(sourcePath, itemSelector, itemObj, fallbackId: key, fallbackTitle: key, fallbackDescription: null, diagnostics);
                    output.Add(new ProjectedCandidate(card["id"]!.GetValue<string>(), tier, card));
                }
                else if (TryGetScalarAsString(val, out var strVal))
                {
                    var synth = new JsonObject { ["id"] = key, ["title"] = strVal };
                    var card = BuildTaskCard(sourcePath, itemSelector, synth, fallbackId: key, fallbackTitle: strVal, fallbackDescription: null, diagnostics);
                    output.Add(new ProjectedCandidate(card["id"]!.GetValue<string>(), tier, card));
                }
                else
                {
                    diagnostics.Add("invalid_task_entry", "Task map entry must be an object or string.", sourcePath, itemSelector);
                }
            }
            return true;
        }

        diagnostics.Add("invalid_tasks_container", "'tasks' must be an array or map.", sourcePath, selectorBase);
        return false;
    }

    private static bool ExtractStepsContainer(
        string sourcePath,
        string selectorBase,
        JsonNode container,
        SourceTier tier,
        List<ProjectedCandidate> output,
        DiagnosticCollector diagnostics)
    {
        if (container is JsonArray arr)
        {
            ExtractArrayTasks(sourcePath, selectorBase, arr, tier, output, diagnostics);
            return true;
        }

        if (container is JsonObject map)
        {
            foreach (var (key, val) in map)
            {
                var itemSelector = $"{selectorBase}.{key}";
                if (val is JsonObject itemObj)
                {
                    var card = BuildTaskCard(sourcePath, itemSelector, itemObj, fallbackId: key, fallbackTitle: key, fallbackDescription: null, diagnostics);
                    output.Add(new ProjectedCandidate(card["id"]!.GetValue<string>(), tier, card));
                }
                else if (TryGetScalarAsString(val, out var strVal))
                {
                    var synth = new JsonObject { ["id"] = key, ["title"] = strVal };
                    var card = BuildTaskCard(sourcePath, itemSelector, synth, fallbackId: key, fallbackTitle: strVal, fallbackDescription: null, diagnostics);
                    output.Add(new ProjectedCandidate(card["id"]!.GetValue<string>(), tier, card));
                }
                else
                {
                    diagnostics.Add("invalid_step_entry", "Step map entry must be an object or string.", sourcePath, itemSelector);
                }
            }
            return true;
        }

        diagnostics.Add("invalid_steps_container", "'steps' must be an array or map.", sourcePath, selectorBase);
        return false;
    }

    private static void ExtractArrayTasks(
        string sourcePath,
        string selectorBase,
        JsonArray arr,
        SourceTier tier,
        List<ProjectedCandidate> output,
        DiagnosticCollector diagnostics)
    {
        for (var i = 0; i < arr.Count; i++)
        {
            var itemSelector = $"{selectorBase}[{i}]";
            var item = arr[i];
            if (item is JsonObject obj)
            {
                var card = BuildTaskCard(sourcePath, itemSelector, obj, fallbackId: null, fallbackTitle: null, fallbackDescription: null, diagnostics);
                output.Add(new ProjectedCandidate(card["id"]!.GetValue<string>(), tier, card));
            }
            else if (TryGetScalarAsString(item, out var strVal) && !string.IsNullOrWhiteSpace(strVal))
            {
                var fallbackId = $"{sourcePath}#{itemSelector}";
                var synth = new JsonObject { ["title"] = strVal };
                var card = BuildTaskCard(sourcePath, itemSelector, synth, fallbackId: fallbackId, fallbackTitle: strVal, fallbackDescription: null, diagnostics, explicitBasis: "selector_fallback");
                output.Add(new ProjectedCandidate(card["id"]!.GetValue<string>(), tier, card));
            }
            else
            {
                diagnostics.Add("invalid_task_entry", "Task or step entry must be an object or non-empty string.", sourcePath, itemSelector);
            }
        }
    }

    private static ProjectedCandidate? BuildMarkdownBodyCard(string path, string body)
    {
        var trimmed = TrimBodyOrNull(body);
        if (trimmed is null)
        {
            return null;
        }

        var heading = ExtractMarkdownHeading(body) ?? GetFileStem(path);
        var truncated = false;
        var id = Truncate(GetFileStem(path), MaxDisplayChars, out var idTrunc);
        var title = Truncate(heading, MaxDisplayChars, out var titleTrunc);
        var desc = Truncate(trimmed, MaxDisplayChars, out var descTrunc);
        truncated = idTrunc || titleTrunc || descTrunc;

        var card = new JsonObject
        {
            ["id"] = id,
            ["title"] = title,
            ["status"] = null,
            ["description"] = desc,
            ["result_summary"] = "",
            ["owner_skill"] = null,
            ["deferred_reason"] = "",
            ["dependencies"] = new JsonArray(),
            ["details_truncated"] = truncated,
            ["source_path"] = path,
            ["source_selector"] = "markdown_body",
            ["identity_basis"] = "path_fallback"
        };

        return new ProjectedCandidate(id, SourceTier.CanonicalTasks, card);
    }

    private static JsonObject BuildTaskCard(
        string sourcePath,
        string sourceSelector,
        JsonObject obj,
        string? fallbackId,
        string? fallbackTitle,
        string? fallbackDescription,
        DiagnosticCollector diagnostics,
        string? explicitBasis = null)
    {
        var meta = obj.TryGetPropertyValue("metadata", out var metaNode) && metaNode is JsonObject mo ? mo : null;

        string id;
        string identityBasis;
        if (TryExtractTextField(obj, ["id", "task_id", "key"], out var topId))
        {
            id = topId;
            identityBasis = explicitBasis ?? "explicit_id";
        }
        else if (meta is not null && TryExtractTextField(meta, ["id", "task_id", "key"], out var metaId))
        {
            id = metaId;
            identityBasis = explicitBasis ?? "metadata_id";
        }
        else if (!string.IsNullOrWhiteSpace(fallbackId))
        {
            id = fallbackId;
            identityBasis = explicitBasis ?? "map_key";
        }
        else if (meta is not null && TryExtractTextField(meta, ["name"], out var metaName))
        {
            id = metaName;
            identityBasis = "metadata_name";
        }
        else if (sourceSelector is "root" or "frontmatter")
        {
            id = GetFileStem(sourcePath);
            identityBasis = "path_fallback";
        }
        else
        {
            id = $"{sourcePath}#{sourceSelector}";
            identityBasis = "selector_fallback";
        }

        string title;
        if (TryExtractTextField(obj, ["title", "name", "summary", "subject"], out var topTitle))
        {
            title = topTitle;
        }
        else if (meta is not null && TryExtractTextField(meta, ["title", "name", "summary", "subject"], out var metaTitle))
        {
            title = metaTitle;
        }
        else if (!string.IsNullOrWhiteSpace(fallbackTitle))
        {
            title = fallbackTitle;
        }
        else
        {
            title = id;
        }

        string? status = null;
        if (TryExtractOptionalStatus(obj, meta, sourcePath, sourceSelector, diagnostics, out var extractedStatus))
        {
            status = extractedStatus;
        }

        string? description = null;
        if (TryExtractTextField(obj, ["description", "details", "body", "notes"], out var topDesc))
        {
            description = topDesc;
        }
        else if (meta is not null && TryExtractTextField(meta, ["description", "details", "body", "notes"], out var metaDesc))
        {
            description = metaDesc;
        }
        else if (!string.IsNullOrWhiteSpace(fallbackDescription))
        {
            description = fallbackDescription;
        }

        string? result = null;
        if (TryExtractTextField(obj, ["result_summary", "result", "outcome"], out var topResult))
        {
            result = topResult;
        }
        else if (meta is not null && TryExtractTextField(meta, ["result_summary", "result", "outcome"], out var metaResult))
        {
            result = metaResult;
        }
        else
        {
            result = ResultSummary(obj) ?? ResultSummary(meta);
        }

        var detailsTruncated = false;
        sourceSelector = Truncate(sourceSelector, MaxDisplayChars, out var selectorTruncated);
        detailsTruncated |= selectorTruncated;
        id = Truncate(id, MaxDisplayChars, out var t1); detailsTruncated |= t1;
        title = Truncate(title, MaxDisplayChars, out var t2); detailsTruncated |= t2;
        if (status is not null)
        {
            status = Truncate(status, MaxDisplayChars, out var t3);
            detailsTruncated |= t3;
        }
        if (description is not null)
        {
            description = Truncate(description, MaxDisplayChars, out var t4);
            detailsTruncated |= t4;
        }
        if (result is not null)
        {
            result = Truncate(result, MaxDisplayChars, out var t5);
            detailsTruncated |= t5;
        }

        var dependencies = ExtractDependencies(obj, meta, sourcePath, sourceSelector, diagnostics, out var depsTruncated);
        detailsTruncated |= depsTruncated;

        string? Field(string key) {
            if (!TryExtractTextField(obj, [key], out var value) && (meta is null || !TryExtractTextField(meta, [key], out value))) return null;
            var bounded = Truncate(value, MaxDisplayChars, out var limited);
            detailsTruncated |= limited;
            return bounded;
        }
        var ownerSkill = Field("owner_skill");
        var deferredReason = Field("deferred_reason");
        var card = new JsonObject
        {
            ["id"] = id,
            ["title"] = title,
            ["status"] = status,
            ["description"] = description ?? "",
            ["result_summary"] = result ?? "",
            ["owner_skill"] = ownerSkill,
            ["deferred_reason"] = deferredReason ?? "",
            ["dependencies"] = dependencies,
            ["details_truncated"] = detailsTruncated,
            ["source_path"] = sourcePath == "manifest" ? null : sourcePath,
            ["source_selector"] = sourceSelector,
            ["identity_basis"] = identityBasis
        };

        return card;
    }

    private static JsonArray ExtractDependencies(JsonObject obj, JsonObject? meta, string sourcePath, string sourceSelector, DiagnosticCollector diagnostics, out bool truncated)
    {
        truncated = false;
        JsonNode? rawDeps = null;
        foreach (var key in new[] { "dependencies", "depends_on", "blocked_by", "requires" })
        {
            if (obj.TryGetPropertyValue(key, out var val) && val is not null)
            {
                rawDeps = val;
                break;
            }
        }

        if (rawDeps is null && meta is not null)
        {
            foreach (var key in new[] { "dependencies", "depends_on", "blocked_by", "requires" })
            {
                if (meta.TryGetPropertyValue(key, out var val) && val is not null)
                {
                    rawDeps = val;
                    break;
                }
            }
        }

        var list = new JsonArray();
        if (rawDeps is null)
        {
            return list;
        }

        if (rawDeps is JsonArray arr)
        {
            foreach (var item in arr)
            {
                if (list.Count >= MaxDependencies)
                {
                    truncated = true;
                    break;
                }

                string? dep = null;
                if (TryGetScalarAsString(item, out var s))
                {
                    dep = s;
                }
                else if (item is JsonObject depObj && TryExtractTextField(depObj, ["id", "task_id", "name"], out var depId))
                {
                    dep = depId;
                }
                else
                {
                    diagnostics.Add("invalid_dependency_entry", "Dependency entry must be a string or object with id.", sourcePath, sourceSelector);
                    continue;
                }

                if (string.IsNullOrWhiteSpace(dep))
                {
                    continue;
                }

                dep = Truncate(dep, MaxDependencyChars, out var depTrunc);
                truncated |= depTrunc;
                list.Add(dep);
            }
            return list;
        }

        if (TryGetScalarAsString(rawDeps, out var single) && !string.IsNullOrWhiteSpace(single))
        {
            single = Truncate(single, MaxDependencyChars, out var depTrunc);
            truncated |= depTrunc;
            list.Add(single);
            return list;
        }

        diagnostics.Add("invalid_dependencies_field", "Dependencies must be an array or string.", sourcePath, sourceSelector);
        return list;
    }


    private static List<JsonObject> MergeByPrecedence(
        List<ProjectedCandidate> canonical,
        List<ProjectedCandidate> inline,
        List<ProjectedCandidate> fallback,
        DiagnosticCollector diagnostics)
    {
        var byId = new Dictionary<string, (SourceTier Tier, JsonObject Card)>(StringComparer.Ordinal);
        var orderedIds = new List<string>();

        void ProcessTier(List<ProjectedCandidate> candidates)
        {
            foreach (var c in candidates)
            {
                if (byId.TryGetValue(c.Id, out var existing))
                {
                    if (existing.Tier == c.Tier)
                    {
                        diagnostics.Add(
                            "duplicate_task_id",
                            $"Duplicate task id '{c.Id}' conflicts with '{existing.Card["source_path"]?.GetValue<string>()}' ({existing.Card["source_selector"]?.GetValue<string>()}).",
                            c.Card["source_path"]?.GetValue<string>(),
                            c.Card["source_selector"]?.GetValue<string>());
                    }
                    continue;
                }

                byId[c.Id] = (c.Tier, c.Card);
                orderedIds.Add(c.Id);
            }
        }

        ProcessTier(canonical);
        ProcessTier(inline);
        ProcessTier(fallback);

        var result = new List<JsonObject>(orderedIds.Count);
        foreach (var id in orderedIds)
        {
            result.Add(byId[id].Card);
        }
        return result;
    }

    private static JsonObject BuildPagedResponse(
        List<JsonObject> allTasks,
        int offset,
        int limit,
        DiagnosticCollector diagnostics,
        JsonObject? versionInfo)
    {
        var total = allTasks.Count;
        var pageTasks = new JsonArray();
        // Count the published version identity in the same budget as the cards.
        var response = versionInfo?.DeepClone().AsObject() ?? new JsonObject();
        response["projection_version"] = ProjectionVersion;
        response["tasks"] = pageTasks;
        response["total"] = total;
        response["offset"] = offset;
        response["has_more"] = false;
        response["projection_complete"] = diagnostics.TotalCount == 0;
        response["issue_count"] = diagnostics.TotalCount;
        response["issues"] = diagnostics.Items;

        // "false" reserves one more byte than "true". Each following card needs a comma.
        static int Bytes(JsonNode value) => Encoding.UTF8.GetByteCount(ReplicaHash.Canonical(value));
        int remaining = MaxResponseBytes - Bytes(response);
        var maxCount = Math.Min(limit, Math.Max(0, total - offset));
        for (var i = 0; i < maxCount; i++)
        {
            var card = allTasks[offset + i];
            var bytes = Bytes(card) + (i == 0 ? 0 : 1);
            if (bytes > remaining)
            {
                if (i > 0) break;
                // Escaped controls can cost six bytes per character. Bound the preview
                // before yielding the first row so offset + tasks.length always advances.
                foreach (var key in new[] { "title", "description", "result_summary", "deferred_reason" })
                    card[key] = Truncate(card[key]!.GetValue<string>(), MaxDisplayChars / 4, out _);
                card["details_truncated"] = true;
                bytes = Bytes(card);
                if (bytes > remaining) throw new ReplicaFault("invalid_board_size", 400);
            }
            pageTasks.Add(card);
            remaining -= bytes;
        }

        response["has_more"] = (offset + pageTasks.Count) < total;
        return response;
    }

    private static bool TryExtractOptionalStatus(
        JsonObject obj,
        JsonObject? meta,
        string sourcePath,
        string sourceSelector,
        DiagnosticCollector diagnostics,
        out string? status)
    {
        status = null;
        JsonNode? raw = null;
        foreach (var key in new[] { "status", "state" })
        {
            if (obj.TryGetPropertyValue(key, out var val))
            {
                raw = val;
                if (val is not null)
                {
                    break;
                }
            }
        }

        if (raw is null && meta is not null)
        {
            foreach (var key in new[] { "status", "state" })
            {
                if (meta.TryGetPropertyValue(key, out var val) && val is not null)
                {
                    raw = val;
                    break;
                }
            }
        }

        if (raw is null || raw.GetValueKind() == JsonValueKind.Null)
        {
            return true;
        }

        if (raw.GetValueKind() == JsonValueKind.String)
        {
            status = raw.GetValue<string>();
            return true;
        }

        if (TryGetScalarAsString(raw, out var scalarStr))
        {
            status = scalarStr;
            return true;
        }

        diagnostics.Add("invalid_task_status", "Task status must be a string or null.", sourcePath, sourceSelector);
        return false;
    }

    private static string? ResultSummary(JsonObject? task) =>
        task?["result"] is JsonObject result && result["summary"] is JsonValue summary &&
        summary.TryGetValue<string>(out var text) && !string.IsNullOrWhiteSpace(text) ? text : null;

    private static bool TryExtractTextField(JsonObject obj, string[] candidateKeys, out string value)
    {
        foreach (var key in candidateKeys)
        {
            if (obj.TryGetPropertyValue(key, out var node) && TryGetScalarAsString(node, out var s) && !string.IsNullOrEmpty(s))
            {
                value = s;
                return true;
            }
        }

        value = string.Empty;
        return false;
    }

    private static bool TryGetScalarAsString(JsonNode? node, out string value)
    {
        if (node is null)
        {
            value = string.Empty;
            return false;
        }

        switch (node.GetValueKind())
        {
            case JsonValueKind.String:
                value = node.GetValue<string>();
                return true;
            case JsonValueKind.Number:
                if (node is JsonValue numVal && numVal.TryGetValue<JsonElement>(out var numElem))
                {
                    value = numElem.GetRawText();
                    return true;
                }
                value = node.ToJsonString();
                return true;
            case JsonValueKind.True:
                value = "true";
                return true;
            case JsonValueKind.False:
                value = "false";
                return true;
            default:
                value = string.Empty;
                return false;
        }
    }

    private static bool TryGetInt64(JsonNode node, out long value)
    {
        if (node is JsonValue jv)
        {
            if (jv.TryGetValue<long>(out value))
            {
                return true;
            }
            if (jv.TryGetValue<int>(out var i))
            {
                value = i;
                return true;
            }
            if (jv.TryGetValue<JsonElement>(out var elem) && elem.ValueKind == JsonValueKind.Number && elem.TryGetInt64(out value))
            {
                return true;
            }
        }

        value = 0;
        return false;
    }

    private static bool LooksLikeSingleTaskWithSubtasks(JsonObject obj)
    {
        return obj.ContainsKey("id") || obj.ContainsKey("title") || obj.ContainsKey("status");
    }

    private static bool LooksLikeTaskObject(JsonObject obj, bool isFrontmatter)
    {
        if (TryExtractTextField(obj, ["task_id"], out _)) return true;
        if (obj.TryGetPropertyValue("kind", out var k) && k?.GetValueKind() == JsonValueKind.String && string.Equals(k.GetValue<string>(), "task", StringComparison.OrdinalIgnoreCase))
        {
            return true;
        }
        if (obj.TryGetPropertyValue("type", out var t) && t?.GetValueKind() == JsonValueKind.String && string.Equals(t.GetValue<string>(), "task", StringComparison.OrdinalIgnoreCase))
        {
            return true;
        }
        if (obj.TryGetPropertyValue("metadata", out var m) && m is JsonObject mo && (mo.ContainsKey("id") || mo.ContainsKey("task_id")))
        {
            return true;
        }
        if (isFrontmatter && (obj.ContainsKey("id") || obj.ContainsKey("task_id") || obj.ContainsKey("status")))
        {
            return true;
        }
        return false;
    }

    private static bool IsCanonicalTaskPath(string path) => path.StartsWith("tasks/", StringComparison.Ordinal);

    private static bool IsRegularFileMode(string mode)
    {
        if (mode.Length != 6)
        {
            return false;
        }
        foreach (var ch in mode)
        {
            if (ch < '0' || ch > '7')
            {
                return false;
            }
        }
        return mode.StartsWith("100", StringComparison.Ordinal);
    }

    private static string GetExtensionLower(string path)
    {
        var slash = path.LastIndexOf('/');
        var fileName = slash >= 0 ? path[(slash + 1)..] : path;
        var dot = fileName.LastIndexOf('.');
        return dot >= 0 ? fileName[dot..].ToLowerInvariant() : string.Empty;
    }

    private static string GetFileStem(string path)
    {
        var slash = path.LastIndexOf('/');
        var fileName = slash >= 0 ? path[(slash + 1)..] : path;
        var dot = fileName.LastIndexOf('.');
        return dot > 0 ? fileName[..dot] : fileName;
    }

    private static string Truncate(string input, int maxLength, out bool wasTruncated)
    {
        if (input.Length <= maxLength)
        {
            wasTruncated = false;
            return input;
        }

        wasTruncated = true;
        var cut = maxLength;
        if (cut > 0 && char.IsHighSurrogate(input[cut - 1]))
        {
            cut--;
        }
        return input[..cut];
    }

    private static bool TrySplitFrontmatter(
        string text,
        out bool hasOpeningFence,
        out string yamlBlock,
        out string body,
        out bool unterminated)
    {
        hasOpeningFence = false;
        yamlBlock = string.Empty;
        body = text;
        unterminated = false;

        var firstNewline = text.IndexOf('\n');
        var firstLine = firstNewline >= 0 ? text[..firstNewline] : text;
        if (firstLine.EndsWith('\r'))
        {
            firstLine = firstLine[..^1];
        }

        if (!IsFenceLine(firstLine, "---"))
        {
            return false;
        }

        hasOpeningFence = true;
        if (firstNewline < 0)
        {
            unterminated = true;
            return false;
        }

        var pos = firstNewline + 1;
        var yamlStart = pos;
        while (pos <= text.Length)
        {
            var nextNewline = text.IndexOf('\n', pos);
            var lineEnd = nextNewline >= 0 ? nextNewline : text.Length;
            var line = text[pos..lineEnd];
            if (line.EndsWith('\r'))
            {
                line = line[..^1];
            }

            if (IsFenceLine(line, "---"))
            {
                yamlBlock = text[yamlStart..pos];
                body = nextNewline >= 0 ? text[(nextNewline + 1)..] : string.Empty;
                return true;
            }

            if (nextNewline < 0)
            {
                break;
            }
            pos = nextNewline + 1;
        }

        unterminated = true;
        return false;
    }

    private static bool IsFenceLine(string line, string fence)
    {
        if (!line.StartsWith(fence, StringComparison.Ordinal))
        {
            return false;
        }
        for (var i = fence.Length; i < line.Length; i++)
        {
            if (line[i] != ' ' && line[i] != '\t')
            {
                return false;
            }
        }
        return true;
    }

    private static string? ExtractMarkdownHeading(string body)
    {
        using var reader = new StringReader(body);
        string? line;
        while ((line = reader.ReadLine()) is not null)
        {
            var trimmed = line.Trim();
            if (trimmed.StartsWith('#'))
            {
                var heading = trimmed.TrimStart('#').Trim();
                if (!string.IsNullOrEmpty(heading))
                {
                    return heading;
                }
            }
        }
        return null;
    }

    private static string? TrimBodyOrNull(string body)
    {
        var trimmed = body.Trim();
        return trimmed.Length == 0 ? null : trimmed;
    }

    private sealed class YamlParseState
    {
        public Dictionary<string, JsonNode?> Anchors { get; } = new(StringComparer.Ordinal);
        public int AliasExpansions { get; set; }
        public int TotalNodes { get; set; }

        public void CountNode(int delta = 1)
        {
            TotalNodes += delta;
            if (TotalNodes > MaxYamlNodes)
            {
                throw new ReplicaFault("yaml_node_limit_exceeded", 400);
            }
        }
    }

    private static JsonNode? ParseBoundedCoreYaml(string yamlText)
    {
        var parser = new Parser(new StringReader(yamlText));
        var state = new YamlParseState();

        if (!parser.MoveNext() || parser.Current is not StreamStart)
        {
            throw new ReplicaFault("invalid_yaml_stream", 400);
        }

        if (!parser.MoveNext())
        {
            throw new ReplicaFault("invalid_yaml_stream", 400);
        }

        if (parser.Current is StreamEnd)
        {
            return null;
        }

        if (parser.Current is not DocumentStart)
        {
            throw new ReplicaFault("invalid_yaml_document", 400);
        }

        if (!parser.MoveNext())
        {
            throw new ReplicaFault("invalid_yaml_document", 400);
        }

        if (parser.Current is DocumentEnd)
        {
            if (parser.MoveNext() && parser.Current is not StreamEnd)
            {
                throw new ReplicaFault("multiple_yaml_documents", 400);
            }
            return null;
        }

        var root = ParseYamlNode(parser, state, depth: 0);

        if (!parser.MoveNext() || parser.Current is not DocumentEnd)
        {
            throw new ReplicaFault("invalid_yaml_document_end", 400);
        }

        if (!parser.MoveNext() || parser.Current is not StreamEnd)
        {
            throw new ReplicaFault("multiple_yaml_documents", 400);
        }

        return root;
    }

    private static JsonNode? ParseYamlNode(IParser parser, YamlParseState state, int depth)
    {
        if (depth > MaxYamlDepth)
        {
            throw new ReplicaFault("yaml_depth_exceeded", 400);
        }

        switch (parser.Current)
        {
            case Scalar scalar:
            {
                state.CountNode();
                ValidateYamlTag(scalar.Tag, expectedKind: "scalar");
                var val = ResolveCoreScalar(scalar);
                RegisterAnchor(state, scalar.Anchor, val);
                return val;
            }
            case AnchorAlias alias:
            {
                state.AliasExpansions++;
                if (state.AliasExpansions > MaxYamlAliases)
                {
                    throw new ReplicaFault("yaml_alias_limit_exceeded", 400);
                }

                var aliasName = alias.Value.ToString();
                if (!state.Anchors.TryGetValue(aliasName, out var target))
                {
                    throw new ReplicaFault("yaml_unknown_or_cyclic_alias", 400);
                }

                var nodeCount = CountJsonNodes(target);
                state.CountNode(nodeCount);
                return target?.DeepClone();
            }
            case SequenceStart seqStart:
            {
                state.CountNode();
                ValidateYamlTag(seqStart.Tag, expectedKind: "seq");
                var arr = new JsonArray();
                while (parser.MoveNext())
                {
                    if (parser.Current is SequenceEnd)
                    {
                        RegisterAnchor(state, seqStart.Anchor, arr);
                        return arr;
                    }
                    arr.Add(ParseYamlNode(parser, state, depth + 1));
                }
                throw new ReplicaFault("unterminated_yaml_sequence", 400);
            }
            case MappingStart mapStart:
            {
                state.CountNode();
                ValidateYamlTag(mapStart.Tag, expectedKind: "map");
                var obj = new JsonObject();
                var seenKeys = new HashSet<string>(StringComparer.Ordinal);
                while (parser.MoveNext())
                {
                    if (parser.Current is MappingEnd)
                    {
                        RegisterAnchor(state, mapStart.Anchor, obj);
                        return obj;
                    }

                    var keyNode = ParseYamlNode(parser, state, depth + 1);
                    if (!TryConvertYamlKeyToString(keyNode, out var key))
                    {
                        throw new ReplicaFault("yaml_non_scalar_key", 400);
                    }

                    if (!seenKeys.Add(key))
                    {
                        throw new ReplicaFault("yaml_duplicate_key", 400);
                    }

                    if (!parser.MoveNext())
                    {
                        throw new ReplicaFault("unterminated_yaml_mapping", 400);
                    }

                    var valNode = ParseYamlNode(parser, state, depth + 1);
                    obj[key] = valNode;
                }
                throw new ReplicaFault("unterminated_yaml_mapping", 400);
            }
            default:
                throw new ReplicaFault("unexpected_yaml_event", 400);
        }
    }

    private static void RegisterAnchor(YamlParseState state, AnchorName anchor, JsonNode? node)
    {
        if (!anchor.IsEmpty)
        {
            state.Anchors[anchor.ToString()] = node?.DeepClone();
        }
    }

    private static int CountJsonNodes(JsonNode? node)
    {
        return node switch
        {
            null => 1,
            JsonValue => 1,
            JsonArray arr => 1 + arr.Sum(CountJsonNodes),
            JsonObject obj => 1 + obj.Sum(static kv => CountJsonNodes(kv.Value)),
            _ => 1
        };
    }

    private static bool TryConvertYamlKeyToString(JsonNode? keyNode, out string key)
    {
        if (keyNode is null)
        {
            key = "null";
            return true;
        }

        return TryGetScalarAsString(keyNode, out key);
    }

    private static void ValidateYamlTag(TagName tag, string expectedKind)
    {
        if (tag.IsEmpty)
        {
            return;
        }

        var t = tag.ToString();
        var valid = expectedKind switch
        {
            "seq" => t is "tag:yaml.org,2002:seq",
            "map" => t is "tag:yaml.org,2002:map",
            "scalar" => t is "tag:yaml.org,2002:null" or "tag:yaml.org,2002:bool" or "tag:yaml.org,2002:int" or "tag:yaml.org,2002:float" or "tag:yaml.org,2002:str",
            _ => false
        };

        if (!valid)
        {
            throw new ReplicaFault("unsupported_yaml_tag", 400);
        }
    }

    private static JsonNode? ResolveCoreScalar(Scalar scalar)
    {
        var raw = scalar.Value;
        if (!scalar.Tag.IsEmpty)
        {
            return scalar.Tag.ToString() switch
            {
                "tag:yaml.org,2002:null" => raw is "" or "null" or "Null" or "NULL" or "~" ? null : throw new ReplicaFault("invalid_yaml_null", 400),
                "tag:yaml.org,2002:bool" => ResolveCoreBool(raw) is bool b ? JsonValue.Create(b) : throw new ReplicaFault("invalid_yaml_bool", 400),
                "tag:yaml.org,2002:int" => ResolveCoreInt(raw) is long l ? JsonValue.Create(l) : throw new ReplicaFault("invalid_yaml_int", 400),
                "tag:yaml.org,2002:float" => ResolveCoreFloat(raw),
                "tag:yaml.org,2002:str" => JsonValue.Create(raw),
                _ => throw new ReplicaFault("unsupported_yaml_tag", 400)
            };
        }

        if (scalar.Style != ScalarStyle.Plain)
        {
            return JsonValue.Create(raw);
        }

        if (raw is "" or "null" or "Null" or "NULL" or "~")
        {
            return null;
        }

        if (ResolveCoreBool(raw) is bool bVal)
        {
            return JsonValue.Create(bVal);
        }

        if (ResolveCoreInt(raw) is long lVal)
        {
            return JsonValue.Create(lVal);
        }

        if (IsCoreFloatLexical(raw))
        {
            return ResolveCoreFloat(raw);
        }

        if (raw is ".inf" or ".Inf" or ".INF" or "+.inf" or "+.Inf" or "+.INF" or "-.inf" or "-.Inf" or "-.INF" or ".nan" or ".NaN" or ".NAN")
        {
            throw new ReplicaFault("unsupported_yaml_nonfinite_float", 400);
        }

        return JsonValue.Create(raw);
    }

    private static bool? ResolveCoreBool(string raw) => raw switch
    {
        "true" or "True" or "TRUE" => true,
        "false" or "False" or "FALSE" => false,
        _ => null
    };

    private static long? ResolveCoreInt(string raw)
    {
        if (raw.Length == 0)
        {
            return null;
        }

        if (raw.StartsWith("0x", StringComparison.Ordinal))
        {
            var hex = raw[2..];
            if (hex.Length > 0 && IsAllHex(hex) && long.TryParse(hex, NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture, out var hexVal))
            {
                return hexVal;
            }
            return null;
        }

        if (raw.StartsWith("0o", StringComparison.Ordinal))
        {
            var oct = raw[2..];
            if (oct.Length > 0 && IsAllOctal(oct))
            {
                try
                {
                    return Convert.ToInt64(oct, 8);
                }
                catch (OverflowException)
                {
                    return null;
                }
            }
            return null;
        }

        var start = (raw[0] == '+' || raw[0] == '-') ? 1 : 0;
        if (start < raw.Length && IsAllDigits(raw.AsSpan(start)) && long.TryParse(raw, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out var decVal))
        {
            return decVal;
        }

        return null;
    }

    private static bool IsCoreFloatLexical(string raw)
    {
        if (raw.Length == 0)
        {
            return false;
        }

        var i = (raw[0] == '+' || raw[0] == '-') ? 1 : 0;
        if (i >= raw.Length)
        {
            return false;
        }

        var hasIntDigits = false;
        while (i < raw.Length && char.IsAsciiDigit(raw[i]))
        {
            hasIntDigits = true;
            i++;
        }

        var hasDot = false;
        var hasFracDigits = false;
        if (i < raw.Length && raw[i] == '.')
        {
            hasDot = true;
            i++;
            while (i < raw.Length && char.IsAsciiDigit(raw[i]))
            {
                hasFracDigits = true;
                i++;
            }
        }

        if (!hasIntDigits && !hasFracDigits)
        {
            return false;
        }

        var hasExp = false;
        if (i < raw.Length && (raw[i] == 'e' || raw[i] == 'E'))
        {
            hasExp = true;
            i++;
            if (i < raw.Length && (raw[i] == '+' || raw[i] == '-'))
            {
                i++;
            }
            var expDigits = false;
            while (i < raw.Length && char.IsAsciiDigit(raw[i]))
            {
                expDigits = true;
                i++;
            }
            if (!expDigits)
            {
                return false;
            }
        }

        return i == raw.Length && (hasDot || hasExp);
    }

    private static JsonNode ResolveCoreFloat(string raw)
    {
        if (raw is ".inf" or ".Inf" or ".INF" or "+.inf" or "+.Inf" or "+.INF" or "-.inf" or "-.Inf" or "-.INF" or ".nan" or ".NaN" or ".NAN")
        {
            throw new ReplicaFault("unsupported_yaml_nonfinite_float", 400);
        }

        if (!IsCoreFloatLexical(raw) || !double.TryParse(raw, NumberStyles.Float, CultureInfo.InvariantCulture, out var d) || !double.IsFinite(d))
        {
            throw new ReplicaFault("invalid_yaml_float", 400);
        }

        return JsonValue.Create(d)!;
    }

    private static bool IsAllDigits(ReadOnlySpan<char> span)
    {
        foreach (var ch in span)
        {
            if (ch < '0' || ch > '9')
            {
                return false;
            }
        }
        return true;
    }

    private static bool IsAllOctal(string s)
    {
        foreach (var ch in s)
        {
            if (ch < '0' || ch > '7')
            {
                return false;
            }
        }
        return true;
    }

    private static bool IsAllHex(string s)
    {
        foreach (var ch in s)
        {
            if (!char.IsAsciiHexDigit(ch))
            {
                return false;
            }
        }
        return true;
    }
}
