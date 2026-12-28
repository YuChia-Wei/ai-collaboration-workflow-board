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
    private static readonly JsonSerializerOptions CompactJsonOptions = new()
    {
        WriteIndented = false,
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping
    };

    private static readonly JsonSerializerOptions ReadableJsonOptions = new()
    {
        WriteIndented = true,
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping
    };

    private static readonly JsonDocumentOptions StrictJsonDocumentOptions = new()
    {
        AllowTrailingCommas = false,
        CommentHandling = JsonCommentHandling.Disallow
    };

    public static async Task<int> Main(string[] args)
    {
        using var cts = new CancellationTokenSource();
        Console.CancelKeyPress += (_, e) =>
        {
            e.Cancel = true;
            cts.Cancel();
        };

        if (!CliOptions.TryParse(args, out var options, out var parseError))
        {
            await WriteCliErrorAsync(parseError ?? "Invalid command line arguments.");
            return 1;
        }

        if (!LoopbackSecurity.TryValidateBaseUri(options.BaseUrl, out var baseUri, out var uriError))
        {
            await WriteCliErrorAsync(uriError ?? "Invalid base URL.");
            return 1;
        }

        string? token = ReadWorkflowTokenFromEnvironment();
        using var httpClient = LoopbackSecurity.CreateProtectedHttpClient(baseUri, token);

        if (options.Command == "mcp")
        {
            Guid? mcpProductId = null;
            if (options.ProductRaw is not null)
            {
                if (!Guid.TryParse(options.ProductRaw, out var parsedMcpProduct))
                {
                    await WriteCliErrorAsync("Invalid --product GUID.");
                    return 1;
                }

                mcpProductId = parsedMcpProduct;
            }

            var mcpServer = new McpStdioServer(httpClient, baseUri, mcpProductId);
            await mcpServer.RunAsync(cts.Token);
            return 0;
        }

        if (!TryResolveProductGuid(options.ProductRaw, out var productId, out var productError))
        {
            await WriteCliErrorAsync(productError ?? "Missing or invalid product GUID.");
            return 1;
        }

        var gateway = new GatewayClient(httpClient, baseUri, productId);

        return options.Command switch
        {
            "context" => await RunContextAsync(gateway, options, cts.Token),
            "list" => await RunListAsync(gateway, options, cts.Token),
            "operation" => await RunOperationAsync(gateway, options, cts.Token),
            "export" => await RunExportAsync(gateway, options, cts.Token),
            "submit" => await RunSubmitAsync(gateway, options, cts.Token),
            _ => await FailUnknownCommandAsync(options.Command)
        };
    }

    private static async Task<int> FailUnknownCommandAsync(string command)
    {
        await WriteCliErrorAsync($"Unsupported subcommand '{command}'.");
        return 1;
    }

    private static async Task<int> RunContextAsync(GatewayClient gateway, CliOptions options, CancellationToken ct)
    {
        if (string.IsNullOrWhiteSpace(options.WorkflowId))
        {
            await WriteCliErrorAsync("--workflow is required for 'context'.");
            return 1;
        }

        var result = await gateway.GetWorkflowContextAsync(options.Namespace, options.WorkflowId, ct);
        await WriteStatusDataAsync(result);
        return result.IsSuccess ? 0 : 1;
    }

    private static async Task<int> RunListAsync(GatewayClient gateway, CliOptions options, CancellationToken ct)
    {
        var result = await gateway.ListWorkflowsAsync(options.Namespace, options.ExternalLink, ct);
        await WriteStatusDataAsync(result);
        return result.IsSuccess ? 0 : 1;
    }

    private static async Task<int> RunOperationAsync(GatewayClient gateway, CliOptions options, CancellationToken ct)
    {
        if (string.IsNullOrWhiteSpace(options.OperationId))
        {
            await WriteCliErrorAsync("--operation is required for 'operation'.");
            return 1;
        }

        var result = await gateway.GetOperationAsync(options.Namespace, options.OperationId, ct);
        await WriteStatusDataAsync(result);
        return result.IsSuccess ? 0 : 1;
    }

    private static async Task<int> RunExportAsync(GatewayClient gateway, CliOptions options, CancellationToken ct)
    {
        if (string.IsNullOrWhiteSpace(options.OutFile))
        {
            await WriteCliErrorAsync("--out is required for 'export'.");
            return 1;
        }

        var result = await gateway.ExportAsync(options.Namespace, ct);
        if (result.Status == 200)
        {
            try
            {
                string outFullPath = Path.GetFullPath(options.OutFile);
                string? parentDir = Path.GetDirectoryName(outFullPath);
                if (!string.IsNullOrEmpty(parentDir))
                {
                    Directory.CreateDirectory(parentDir);
                }

                string exportJson = result.RawBody ?? result.Data.ToJsonString(ReadableJsonOptions);
                await AtomicFileStore.WriteAllTextAtomicAsync(outFullPath, exportJson, ct);
            }
            catch (Exception ex)
            {
                await WriteCliErrorAsync($"Failed to write export file: {ex.Message}");
                return 1;
            }
        }

        await WriteStatusDataAsync(result);
        return result.IsSuccess ? 0 : 1;
    }

    private static async Task<int> RunSubmitAsync(GatewayClient gateway, CliOptions options, CancellationToken ct)
    {
        if (string.IsNullOrWhiteSpace(options.InputFile))
        {
            await WriteCliErrorAsync("--input is required for 'submit'.");
            return 1;
        }

        if (string.IsNullOrWhiteSpace(options.OutboxDir))
        {
            await WriteCliErrorAsync("--outbox is required for 'submit'.");
            return 1;
        }

        string inputFullPath = Path.GetFullPath(options.InputFile);
        if (!File.Exists(inputFullPath))
        {
            await WriteCliErrorAsync($"Input command file does not exist: '{options.InputFile}'.");
            return 1;
        }

        JsonObject commandObj;
        try
        {
            string rawJson = await File.ReadAllTextAsync(inputFullPath, Encoding.UTF8, ct);
            JsonNode? parsed = JsonNode.Parse(rawJson, documentOptions: StrictJsonDocumentOptions);
            if (parsed is not JsonObject obj)
            {
                await WriteCliErrorAsync("Command input must be a JSON object.");
                return 1;
            }

            commandObj = obj;
        }
        catch (Exception ex) when (ex is JsonException or IOException or UnauthorizedAccessException)
        {
            await WriteCliErrorAsync($"Failed to parse command JSON: {ex.Message}");
            return 1;
        }

        if (!JsonHelpers.TryGetNonBlankString(commandObj, "namespace", out var cmdNamespace))
        {
            await WriteCliErrorAsync("Command envelope requires a non-blank string 'namespace'.");
            return 1;
        }

        if (options.NamespaceExplicitlySet && !string.Equals(options.Namespace, cmdNamespace, StringComparison.Ordinal))
        {
            await WriteCliErrorAsync(
                $"Namespace mismatch: CLI --namespace '{options.Namespace}' does not match command namespace '{cmdNamespace}'.");
            return 1;
        }

        if (!JsonHelpers.TryGetNonBlankString(commandObj, "operation_id", out var operationId))
        {
            await WriteCliErrorAsync("Command envelope requires a non-blank string 'operation_id'.");
            return 1;
        }

        var outboxValidation = await OutboxGitGuard.ValidateAndPrepareOutboxAsync(options.OutboxDir, ct);
        if (!outboxValidation.Allowed)
        {
            await WriteCliErrorAsync(outboxValidation.Error ?? "Outbox path rejected.");
            return 1;
        }

        var outbox = new ProtectedOutbox(outboxValidation.ResolvedPath!, gateway);
        var submitOutcome = await outbox.SubmitAsync(commandObj, cmdNamespace, operationId, ct);

        if (submitOutcome.Entry is not null)
        {
            await Console.Out.WriteLineAsync(submitOutcome.Entry.ToJsonString(ReadableJsonOptions));
        }
        else
        {
            await WriteCliErrorAsync(submitOutcome.Error ?? "Outbox submission rejected.");
        }

        return submitOutcome.Succeeded ? 0 : 1;
    }

    private static bool TryResolveProductGuid(string? cliProduct, out Guid productGuid, out string? error)
    {
        string? raw = cliProduct ?? Environment.GetEnvironmentVariable("BOARD_PRODUCT_ID");
        if (string.IsNullOrWhiteSpace(raw))
        {
            productGuid = Guid.Empty;
            error = "Product GUID is required via --product or BOARD_PRODUCT_ID.";
            return false;
        }

        if (!Guid.TryParse(raw.Trim(), out productGuid) || productGuid == Guid.Empty)
        {
            error = "Product identifier must be a non-empty valid GUID.";
            return false;
        }

        error = null;
        return true;
    }

    private static string? ReadWorkflowTokenFromEnvironment()
    {
        string? raw = Environment.GetEnvironmentVariable("WORKFLOW_TOKEN");
        if (string.IsNullOrWhiteSpace(raw))
        {
            return null;
        }

        string trimmed = raw.Trim();
        if (trimmed.IndexOfAny(['\r', '\n']) >= 0)
        {
            return null;
        }

        return trimmed;
    }

    private static Task WriteStatusDataAsync(HttpCallResult result)
    {
        var envelope = new JsonObject
        {
            ["status"] = result.Status,
            ["data"] = result.Data.DeepClone()
        };
        return Console.Out.WriteLineAsync(envelope.ToJsonString(ReadableJsonOptions));
    }

    private static Task WriteCliErrorAsync(string message)
    {
        var errorObj = new JsonObject
        {
            ["error"] = message
        };
        return Console.Error.WriteLineAsync(errorObj.ToJsonString(CompactJsonOptions));
    }
}
