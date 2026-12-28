#nullable enable

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Security.Cryptography;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Threading;
using System.Threading.Tasks;
using WorkRecords.Domains;

namespace WorkRecords.Cli;

internal static partial class Program
{
    private sealed record OutboxValidationResult(bool Allowed, string? ResolvedPath, string? Error);

    private static class OutboxGitGuard
    {
        public static async Task<OutboxValidationResult> ValidateAndPrepareOutboxAsync(
            string outboxDir,
            CancellationToken ct)
        {
            if (string.IsNullOrWhiteSpace(outboxDir))
            {
                return new OutboxValidationResult(false, null, "Outbox directory path cannot be empty.");
            }

            string fullPath;
            try
            {
                fullPath = Path.GetFullPath(outboxDir);
            }
            catch (Exception ex)
            {
                return new OutboxValidationResult(false, null, $"Invalid outbox path: {ex.Message}");
            }

            if (File.Exists(fullPath))
            {
                return new OutboxValidationResult(false, null, "Outbox path points to an existing file instead of a directory.");
            }

            if (ContainsDotGitSegment(fullPath))
            {
                return new OutboxValidationResult(false, null, "Outbox path must not reside inside '.git'.");
            }

            if (!TryFindExistingAncestor(fullPath, out var existingAncestor, out var relativeTail, out var ancestorError))
            {
                return new OutboxValidationResult(false, null, ancestorError ?? "Unable to resolve outbox parent directory.");
            }

            string resolvedFullPath = ResolveRealTargetPath(existingAncestor, relativeTail);
            if (ContainsDotGitSegment(resolvedFullPath))
            {
                return new OutboxValidationResult(false, null, "Resolved outbox path must not reside inside '.git'.");
            }

            string resolvedAnchor = FindDeepestExistingDirectory(resolvedFullPath);
            var gitCheck = await CheckGitSafetyAsync(resolvedAnchor, resolvedFullPath, ct);
            if (!gitCheck.Allowed)
            {
                return gitCheck;
            }

            try
            {
                Directory.CreateDirectory(fullPath);
            }
            catch (Exception ex)
            {
                return new OutboxValidationResult(false, null, $"Failed to create outbox directory: {ex.Message}");
            }

            return new OutboxValidationResult(true, fullPath, null);
        }

        private static async Task<OutboxValidationResult> CheckGitSafetyAsync(
            string workingDir,
            string targetFullPath,
            CancellationToken ct)
        {
            GitRunResult topLevel = await RunGitAsync(workingDir, ["rev-parse", "--show-toplevel"], ct);
            if (!topLevel.GitAvailable)
            {
                if (HasDotGitInAncestors(workingDir))
                {
                    return new OutboxValidationResult(
                        false,
                        null,
                        "Outbox resides in a Git repository tree and 'git' is unavailable to verify ignore/untracked status.");
                }

                return new OutboxValidationResult(true, targetFullPath, null);
            }

            if (topLevel.ExitCode != 0)
            {
                if (HasDotGitInAncestors(workingDir))
                {
                    return new OutboxValidationResult(
                        false,
                        null,
                        "Outbox resides in a Git directory or repository whose ignore status could not be verified.");
                }

                return new OutboxValidationResult(true, targetFullPath, null);
            }

            string repoRoot = Path.GetFullPath(topLevel.StdOut.Trim());
            string relPath = Path.GetRelativePath(repoRoot, targetFullPath).Replace('\\', '/');

            if (relPath == ".." || relPath.StartsWith("../", StringComparison.Ordinal) || Path.IsPathRooted(relPath))
            {
                return new OutboxValidationResult(true, targetFullPath, null);
            }

            if (relPath == "." || string.IsNullOrEmpty(relPath))
            {
                return new OutboxValidationResult(false, null, "Outbox cannot be the Git repository root.");
            }

            string trimmedRel = relPath.TrimEnd('/');

            GitRunResult lsFiles = await RunGitAsync(repoRoot, ["ls-files", "-z", "--", trimmedRel], ct);
            if (!lsFiles.GitAvailable || lsFiles.ExitCode != 0)
            {
                return new OutboxValidationResult(false, null, "Failed to verify Git tracked status for outbox path.");
            }

            if (!string.IsNullOrEmpty(lsFiles.StdOut))
            {
                return new OutboxValidationResult(false, null, "Outbox path contains or is a Git-tracked path.");
            }

            string dirPatternPath = trimmedRel + "/";
            GitRunResult checkIgnore = await RunGitAsync(repoRoot, ["check-ignore", "-q", "--", dirPatternPath], ct);
            if (!checkIgnore.GitAvailable || checkIgnore.ExitCode != 0)
            {
                return new OutboxValidationResult(
                    false,
                    null,
                    "Outbox path inside a Git repository must be explicitly ignored and untracked.");
            }

            return new OutboxValidationResult(true, targetFullPath, null);
        }

        private static bool ContainsDotGitSegment(string fullPath)
        {
            string[] segments = fullPath.Split(
                [Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar],
                StringSplitOptions.RemoveEmptyEntries);

            foreach (string segment in segments)
            {
                if (string.Equals(segment, ".git", StringComparison.OrdinalIgnoreCase))
                {
                    return true;
                }
            }

            return false;
        }

        private static bool TryFindExistingAncestor(
            string fullPath,
            out string existingAncestor,
            out string? relativeTail,
            out string? error)
        {
            existingAncestor = string.Empty;
            relativeTail = null;
            error = null;

            string? current = fullPath;
            var missingSegments = new Stack<string>();

            while (!string.IsNullOrEmpty(current))
            {
                if (Directory.Exists(current))
                {
                    existingAncestor = current;
                    relativeTail = missingSegments.Count > 0 ? Path.Combine([.. missingSegments]) : null;
                    return true;
                }

                if (File.Exists(current))
                {
                    error = $"Outbox ancestor '{current}' is a file, not a directory.";
                    return false;
                }

                string name = Path.GetFileName(current);
                string? parent = Path.GetDirectoryName(current);
                if (string.IsNullOrEmpty(parent) || string.Equals(parent, current, StringComparison.Ordinal))
                {
                    break;
                }

                if (!string.IsNullOrEmpty(name))
                {
                    missingSegments.Push(name);
                }

                current = parent;
            }

            error = "No existing ancestor directory found for outbox path.";
            return false;
        }

        private static string ResolveRealTargetPath(string existingAncestor, string? relativeTail)
        {
            string resolvedAnchor = existingAncestor;
            try
            {
                FileSystemInfo? target = Directory.ResolveLinkTarget(existingAncestor, returnFinalTarget: true);
                if (target is not null)
                {
                    resolvedAnchor = target.FullName;
                }
            }
            catch
            {
                resolvedAnchor = existingAncestor;
            }

            return string.IsNullOrEmpty(relativeTail)
                ? Path.GetFullPath(resolvedAnchor)
                : Path.GetFullPath(Path.Combine(resolvedAnchor, relativeTail));
        }

        private static string FindDeepestExistingDirectory(string fullPath)
        {
            string? current = fullPath;
            while (!string.IsNullOrEmpty(current))
            {
                if (Directory.Exists(current))
                {
                    return current;
                }

                string? parent = Path.GetDirectoryName(current);
                if (string.IsNullOrEmpty(parent) || string.Equals(parent, current, StringComparison.Ordinal))
                {
                    break;
                }

                current = parent;
            }

            return fullPath;
        }

        private static bool HasDotGitInAncestors(string startDir)
        {
            string? current = startDir;
            while (!string.IsNullOrEmpty(current))
            {
                string dotGit = Path.Combine(current, ".git");
                if (Directory.Exists(dotGit) || File.Exists(dotGit))
                {
                    return true;
                }

                string? parent = Path.GetDirectoryName(current);
                if (string.IsNullOrEmpty(parent) || string.Equals(parent, current, StringComparison.Ordinal))
                {
                    break;
                }

                current = parent;
            }

            return false;
        }

        private sealed record GitRunResult(bool GitAvailable, int ExitCode, string StdOut);

        private static async Task<GitRunResult> RunGitAsync(
            string workingDirectory,
            IReadOnlyList<string> args,
            CancellationToken ct)
        {
            var psi = new ProcessStartInfo
            {
                FileName = "git",
                WorkingDirectory = workingDirectory,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                UseShellExecute = false,
                CreateNoWindow = true
            };

            foreach (string arg in args)
            {
                psi.ArgumentList.Add(arg);
            }

            try
            {
                using Process? process = Process.Start(psi);
                if (process is null)
                {
                    return new GitRunResult(false, -1, string.Empty);
                }

                Task<string> stdoutTask = process.StandardOutput.ReadToEndAsync(ct);
                Task<string> stderrTask = process.StandardError.ReadToEndAsync(ct);
                await process.WaitForExitAsync(ct);
                string stdout = await stdoutTask;
                _ = await stderrTask;
                return new GitRunResult(true, process.ExitCode, stdout);
            }
            catch (Exception ex) when (ex is System.ComponentModel.Win32Exception or FileNotFoundException)
            {
                return new GitRunResult(false, -1, string.Empty);
            }
        }
    }

    private sealed record SubmitOutcome(bool Succeeded, JsonObject? Entry, string? Error);

    private sealed class ProtectedOutbox
    {
        private const int MaxLifetimeAttempts = 3;

        private readonly string _outboxDir;
        private readonly GatewayClient _gateway;

        public ProtectedOutbox(string outboxDir, GatewayClient gateway)
        {
            _outboxDir = outboxDir;
            _gateway = gateway;
        }

        public async Task<SubmitOutcome> SubmitAsync(
            JsonObject commandObj,
            string ns,
            string operationId,
            CancellationToken ct)
        {
            string payloadHash = RecordJson.Hash(commandObj);
            var identity = RecordJson.Hash(new JsonArray(_gateway.Destination, ns, operationId));
            string entryPath = Path.Combine(_outboxDir, identity + ".json");

            await using var crossProcessLock = await AcquireCrossProcessLockAsync(_outboxDir, identity, ct);

            JsonObject entry;
            if (File.Exists(entryPath))
            {
                JsonObject? existing;
                try
                {
                    string existingRaw = await File.ReadAllTextAsync(entryPath, Encoding.UTF8, ct);
                    existing = JsonNode.Parse(existingRaw, documentOptions: StrictJsonDocumentOptions) as JsonObject;
                }
                catch (Exception ex) when (ex is JsonException or IOException)
                {
                    return new SubmitOutcome(false, null, $"Corrupted outbox entry for '{operationId}': {ex.Message}");
                }

                if (existing is null)
                {
                    return new SubmitOutcome(false, null, $"Outbox entry for '{operationId}' is not a JSON object.");
                }

                string? existingHash = GetStoredPayloadHash(existing);
                if (!string.Equals(existingHash, payloadHash, StringComparison.Ordinal))
                {
                    return new SubmitOutcome(
                        false,
                        null,
                        $"Operation ID '{operationId}' already exists in outbox with a different command.");
                }

                entry = existing;
            }
            else
            {
                entry = CreateInitialEntry(operationId, ns, payloadHash, commandObj);
                await SaveEntryAsync(entryPath, entry, ct);
            }

            string currentStatus = JsonHelpers.GetStringOrDefault(entry, "status", "pending");
            if (currentStatus == "accepted")
            {
                return new SubmitOutcome(true, entry, null);
            }

            if (currentStatus is "conflict" or "rejected")
            {
                return new SubmitOutcome(false, entry, null);
            }

            int attempts = JsonHelpers.GetIntOrDefault(entry, "attempts", 0);
            bool retryExhausted = JsonHelpers.GetBoolOrDefault(entry, "retry_exhausted", false);
            if (retryExhausted || attempts >= MaxLifetimeAttempts)
                return await ReconcileExhaustedAsync(entryPath, entry, ns, operationId, payloadHash, attempts, ct);

            attempts += 1;
            entry["attempts"] = attempts;
            entry["updated_at"] = DateTimeOffset.UtcNow.ToString("O");
            await SaveEntryAsync(entryPath, entry, ct);

            HttpCallResult lookup = await _gateway.GetOperationAsync(ns, operationId, ct);
            AppendObservation(entry, attempts, "lookup", lookup);

            if (lookup.Status == 200)
            {
                ApplyReceiptResolution(entry, lookup.Data, payloadHash);
                await SaveEntryAsync(entryPath, entry, ct);
                bool accepted = JsonHelpers.GetStringOrDefault(entry, "status", "pending") == "accepted";
                return new SubmitOutcome(accepted, entry, null);
            }

            if (lookup.Status is 401 or 403)
            {
                entry["status"] = "rejected";
                entry["retry_exhausted"] = false;
                entry["updated_at"] = DateTimeOffset.UtcNow.ToString("O");
                await SaveEntryAsync(entryPath, entry, ct);
                return new SubmitOutcome(false, entry, null);
            }

            if (lookup.Status == 404)
            {
                HttpCallResult postResult = await _gateway.PostCommandAsync(ns, commandObj, ct);
                AppendObservation(entry, attempts, "submit", postResult);

                if (postResult.Status == 200)
                {
                    ApplyReceiptResolution(entry, postResult.Data, payloadHash);
                    await SaveEntryAsync(entryPath, entry, ct);
                    return new SubmitOutcome((string?)entry["status"]=="accepted", entry, null);
                }

                if (postResult.Status == 409)
                {
                    entry["status"] = "conflict";
                    entry["retry_exhausted"] = false;
                    entry["updated_at"] = DateTimeOffset.UtcNow.ToString("O");
                    await SaveEntryAsync(entryPath, entry, ct);
                    return new SubmitOutcome(false, entry, null);
                }

                if (!postResult.IsNetworkFailure && postResult.Status is >= 300 and < 500)
                {
                    entry["status"] = "rejected";
                    entry["retry_exhausted"] = false;
                    entry["updated_at"] = DateTimeOffset.UtcNow.ToString("O");
                    await SaveEntryAsync(entryPath, entry, ct);
                    return new SubmitOutcome(false, entry, null);
                }
            }

            if (attempts >= MaxLifetimeAttempts)
                return await ReconcileExhaustedAsync(entryPath, entry, ns, operationId, payloadHash, attempts, ct);

            entry["status"] = "pending";
            entry["retry_exhausted"] = false;
            entry["updated_at"] = DateTimeOffset.UtcNow.ToString("O");
            await SaveEntryAsync(entryPath, entry, ct);
            return new SubmitOutcome(false, entry, null);
        }

        private static string? GetStoredPayloadHash(JsonObject entry)
        {
            if (JsonHelpers.TryGetNonBlankString(entry, "payload_hash", out var stored))
            {
                return stored;
            }

            if (entry["command"] is JsonObject storedCmd)
            {
                return RecordJson.Hash(storedCmd);
            }

            return null;
        }

        private async Task<SubmitOutcome> ReconcileExhaustedAsync(string path, JsonObject entry, string ns,
            string operationId, string payloadHash, int attempts, CancellationToken ct)
        {
            var result = await _gateway.GetOperationAsync(ns, operationId, ct);
            AppendObservation(entry, attempts, "reconcile", result);
            entry["retry_exhausted"] = true;
            if (result.Status == 200)
                ApplyReceiptResolution(entry, result.Data, payloadHash);
            else if (result.Status is 401 or 403)
            {
                entry["status"] = "rejected";
                entry["retry_exhausted"] = false;
            }
            entry["updated_at"] = DateTimeOffset.UtcNow.ToString("O");
            await SaveEntryAsync(path, entry, ct);
            return new SubmitOutcome((string?)entry["status"] == "accepted", entry, null);
        }

        private static JsonObject CreateInitialEntry(
            string operationId,
            string ns,
            string payloadHash,
            JsonObject commandObj)
        {
            return new JsonObject
            {
                ["operation_id"] = operationId,
                ["namespace"] = ns,
                ["payload_hash"] = payloadHash,
                ["command"] = commandObj.DeepClone(),
                ["status"] = "pending",
                ["attempts"] = 0,
                ["retry_exhausted"] = false,
                ["observations"] = new JsonArray(),
                ["receipt"] = null,
                ["updated_at"] = DateTimeOffset.UtcNow.ToString("O")
            };
        }

        private static void ApplyReceiptResolution(JsonObject entry, JsonNode receiptData, string expectedPayloadHash)
        {
            string? receiptHash = null;
            if (receiptData is JsonObject receiptObj &&
                JsonHelpers.TryGetNonBlankString(receiptObj, "payload_hash", out var hashVal))
            {
                receiptHash = hashVal;
            }

            if (receiptData is not JsonObject receipt || receiptHash is null ||
                receipt["accepted"]?.GetValueKind()!=JsonValueKind.True ||
                !JsonNode.DeepEquals(receipt["operation_id"],entry["operation_id"]) ||
                !JsonNode.DeepEquals(receipt["workflow_id"],entry["command"]!["workflow_id"]))
            {
                entry["status"]="pending";
                entry["updated_at"]=DateTimeOffset.UtcNow.ToString("O");
                return;
            }

            if (string.Equals(receiptHash, expectedPayloadHash, StringComparison.Ordinal))
            {
                entry["status"] = "accepted";
                entry["retry_exhausted"] = false;
                entry["receipt"] = receiptData.DeepClone();
            }
            else
            {
                entry["status"] = "conflict";
                entry["retry_exhausted"] = false;
                entry["receipt"] = receiptData.DeepClone();
            }

            entry["updated_at"] = DateTimeOffset.UtcNow.ToString("O");
        }

        private static void AppendObservation(JsonObject entry, int attempt, string phase, HttpCallResult result)
        {
            if (entry["observations"] is not JsonArray observations)
            {
                observations = new JsonArray();
                entry["observations"] = observations;
            }

            var obs = new JsonObject
            {
                ["attempt"] = attempt,
                ["phase"] = phase,
                ["timestamp"] = DateTimeOffset.UtcNow.ToString("O"),
                ["http_status"] = result.IsNetworkFailure ? null : result.Status,
                ["network_failure"] = result.IsNetworkFailure,
                ["data"] = result.Data.DeepClone()
            };
            observations.Add(obs);
        }

        private static async Task SaveEntryAsync(string entryPath, JsonObject entry, CancellationToken ct)
        {
            string json = entry.ToJsonString(ReadableJsonOptions);
            await AtomicFileStore.WriteAllTextAtomicAsync(entryPath, json, ct);
        }

        private static async Task<IAsyncDisposable> AcquireCrossProcessLockAsync(
            string outboxDir,
            string operationId,
            CancellationToken ct)
        {
            string keyInput = $"{Path.GetFullPath(outboxDir)}\0{operationId}";
            string lockHash = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(keyInput))).ToLowerInvariant();
            string lockDir = Path.GetTempPath();
            string lockPath = Path.Combine(lockDir, $"workrecords-outbox-{lockHash}.lock");

            var deadline = DateTimeOffset.UtcNow.AddSeconds(10);
            while (true)
            {
                ct.ThrowIfCancellationRequested();
                try
                {
                    var fs = new FileStream(
                        lockPath,
                        FileMode.OpenOrCreate,
                        FileAccess.ReadWrite,
                        FileShare.None,
                        bufferSize: 1,
                        useAsync: false);
                    return new FileLockHandle(fs);
                }
                catch (IOException) when (DateTimeOffset.UtcNow < deadline)
                {
                    await Task.Delay(25, ct);
                }
            }
        }

        private sealed class FileLockHandle(FileStream stream) : IAsyncDisposable
        {
            public ValueTask DisposeAsync()
            {
                stream.Dispose();
                return ValueTask.CompletedTask;
            }
        }
    }

    private static class AtomicFileStore
    {
        public static async Task WriteAllTextAtomicAsync(string destinationPath, string content, CancellationToken ct)
        {
            string directory = Path.GetDirectoryName(destinationPath)
                ?? throw new InvalidOperationException("Destination path must include a directory.");
            string fileName = Path.GetFileName(destinationPath);
            string tempPath = Path.Combine(directory, $".{fileName}.{Guid.NewGuid():N}.tmp");

            byte[] bytes = new UTF8Encoding(encoderShouldEmitUTF8Identifier: false).GetBytes(content);
            try
            {
                await using (var fs = new FileStream(
                    tempPath,
                    FileMode.CreateNew,
                    FileAccess.Write,
                    FileShare.None,
                    bufferSize: 4096,
                    useAsync: true))
                {
                    await fs.WriteAsync(bytes, ct);
                    await fs.FlushAsync(ct);
                    fs.Flush(flushToDisk: true);
                }

                File.Move(tempPath, destinationPath, overwrite: true);
            }
            finally
            {
                if (File.Exists(tempPath))
                {
                    try
                    {
                        File.Delete(tempPath);
                    }
                    catch
                    {
                    }
                }
            }
        }
    }
}
