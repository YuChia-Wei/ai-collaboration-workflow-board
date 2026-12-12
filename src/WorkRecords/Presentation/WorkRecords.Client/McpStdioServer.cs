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
    private sealed class McpStdioServer
    {
        private const string ProtocolVersion = "2025-03-26";
        private const string ServerName = "local-workflow-records";
        private const string ServerVersion = "0.1.0";

        private readonly HttpClient _http;
        private readonly Uri _baseUri;
        private readonly Guid? _productId;

        private bool _initializeCompleted;
        private bool _initializedNotificationReceived;

        public McpStdioServer(HttpClient http, Uri baseUri, Guid? productId)
        {
            _http = http;
            _baseUri = baseUri;
            _productId = productId;
        }

        public async Task RunAsync(CancellationToken ct)
        {
            var utf8NoBom = new UTF8Encoding(encoderShouldEmitUTF8Identifier: false);
            using var reader = new StreamReader(Console.OpenStandardInput(), utf8NoBom, detectEncodingFromByteOrderMarks: true);
            await using var writer = new StreamWriter(Console.OpenStandardOutput(), utf8NoBom)
            {
                AutoFlush = true,
                NewLine = "\n"
            };

            while (!ct.IsCancellationRequested)
            {
                string? line;
                try
                {
                    line = await reader.ReadLineAsync(ct);
                }
                catch (OperationCanceledException)
                {
                    break;
                }

                if (line is null)
                {
                    break;
                }

                if (string.IsNullOrWhiteSpace(line))
                {
                    continue;
                }

                JsonObject? response = await HandleLineAsync(line, ct);
                if (response is not null)
                {
                    await writer.WriteLineAsync(response.ToJsonString(CompactJsonOptions));
                }
            }
        }

        private async Task<JsonObject?> HandleLineAsync(string line, CancellationToken ct)
        {
            JsonNode? parsed;
            try
            {
                parsed = JsonNode.Parse(line, documentOptions: StrictJsonDocumentOptions);
            }
            catch (JsonException)
            {
                return BuildError(null, -32700, "Parse error.");
            }

            if (parsed is not JsonObject req)
            {
                return BuildError(null, -32600, "Invalid Request.");
            }

            bool hasId = req.TryGetPropertyValue("id", out JsonNode? rawIdNode);
            if (hasId && !IsValidJsonRpcId(rawIdNode))
            {
                return BuildError(null, -32600, "Invalid Request: invalid id.");
            }

            JsonNode? idNode = hasId ? rawIdNode?.DeepClone() : null;

            if (!JsonHelpers.TryGetNonBlankString(req, "jsonrpc", out var jsonRpcVersion) ||
                !string.Equals(jsonRpcVersion, "2.0", StringComparison.Ordinal))
            {
                return hasId ? BuildError(idNode, -32600, "Invalid Request: jsonrpc must be '2.0'.") : null;
            }

            if (!JsonHelpers.TryGetNonBlankString(req, "method", out var method))
            {
                return hasId ? BuildError(idNode, -32600, "Invalid Request: missing method.") : null;
            }

            req.TryGetPropertyValue("params", out JsonNode? paramsNode);

            if (!hasId)
            {
                HandleNotification(method);
                return null;
            }

            return method switch
            {
                "ping" => BuildResult(idNode, new JsonObject()),
                "initialize" => HandleInitialize(idNode, paramsNode),
                "tools/list" => HandleToolsList(idNode, paramsNode),
                "tools/call" => await HandleToolsCallAsync(idNode, paramsNode, ct),
                _ => BuildError(idNode, -32601, $"Method not found: '{method}'.")
            };
        }

        private void HandleNotification(string method)
        {
            if (method == "notifications/initialized" && _initializeCompleted)
            {
                _initializedNotificationReceived = true;
            }
        }

        private JsonObject HandleInitialize(JsonNode? idNode, JsonNode? paramsNode)
        {
            if (_initializeCompleted)
            {
                return BuildError(idNode, -32600, "Server already initialized.");
            }

            if (paramsNode is not null && paramsNode is not JsonObject)
            {
                return BuildError(idNode, -32602, "Invalid params: initialize params must be an object.");
            }

            _initializeCompleted = true;

            var result = new JsonObject
            {
                ["protocolVersion"] = ProtocolVersion,
                ["capabilities"] = new JsonObject
                {
                    ["tools"] = new JsonObject
                    {
                        ["listChanged"] = false
                    }
                },
                ["serverInfo"] = new JsonObject
                {
                    ["name"] = ServerName,
                    ["version"] = ServerVersion
                }
            };

            return BuildResult(idNode, result);
        }

        private JsonObject HandleToolsList(JsonNode? idNode, JsonNode? paramsNode)
        {
            if (!IsReady())
            {
                return BuildError(idNode, -32600, "Server not initialized; complete initialize and notifications/initialized first.");
            }

            if (paramsNode is not null && paramsNode is not JsonObject)
            {
                return BuildError(idNode, -32602, "Invalid params.");
            }

            var tools = new JsonArray
            {
                new JsonObject
                {
                    ["name"] = "workflow_context",
                    ["description"] = "Read complete local workflow context.",
                    ["inputSchema"] = new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["namespace"] = new JsonObject { ["type"] = "string", ["minLength"] = 1 },
                            ["workflow_id"] = new JsonObject { ["type"] = "string", ["minLength"] = 1 }
                        },
                        ["required"] = new JsonArray("namespace", "workflow_id"),
                        ["additionalProperties"] = false
                    }
                },
                new JsonObject
                {
                    ["name"] = "workflow_command",
                    ["description"] = "Submit a local workflow record command.",
                    ["inputSchema"] = new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["command"] = new JsonObject { ["type"] = "object" }
                        },
                        ["required"] = new JsonArray("command"),
                        ["additionalProperties"] = false
                    }
                },
                new JsonObject
                {
                    ["name"] = "operation_result",
                    ["description"] = "Read receipt for a local workflow operation.",
                    ["inputSchema"] = new JsonObject
                    {
                        ["type"] = "object",
                        ["properties"] = new JsonObject
                        {
                            ["namespace"] = new JsonObject { ["type"] = "string", ["minLength"] = 1 },
                            ["operation_id"] = new JsonObject { ["type"] = "string", ["minLength"] = 1 }
                        },
                        ["required"] = new JsonArray("namespace", "operation_id"),
                        ["additionalProperties"] = false
                    }
                }
            };

            return BuildResult(idNode, new JsonObject { ["tools"] = tools });
        }

        private async Task<JsonObject> HandleToolsCallAsync(JsonNode? idNode, JsonNode? paramsNode, CancellationToken ct)
        {
            if (!IsReady())
            {
                return BuildError(idNode, -32600, "Server not initialized; complete initialize and notifications/initialized first.");
            }

            if (paramsNode is not JsonObject callParams)
            {
                return BuildError(idNode, -32602, "Invalid params: expected object.");
            }

            if (!JsonHelpers.TryGetNonBlankString(callParams, "name", out var toolName))
            {
                return BuildError(idNode, -32602, "Invalid params: missing tool name.");
            }

            if (!callParams.TryGetPropertyValue("arguments", out JsonNode? argsNode) || argsNode is not JsonObject argsObj)
            {
                return BuildError(idNode, -32602, "Invalid params: arguments must be an object.");
            }

            GatewayClient? gateway = CreateGatewayIfConfigured(out var configError);

            switch (toolName)
            {
                case "workflow_context":
                {
                    if (!HasExactKeys(argsObj, "namespace", "workflow_id") ||
                        !JsonHelpers.TryGetNonBlankString(argsObj, "namespace", out var ns) ||
                        !JsonHelpers.TryGetNonBlankString(argsObj, "workflow_id", out var workflowId))
                    {
                        return BuildError(idNode, -32602, "Invalid params for workflow_context.");
                    }

                    if (gateway is null)
                    {
                        return BuildToolCallResult(idNode, new HttpCallResult(500, new JsonObject { ["error"] = configError }, null, false));
                    }

                    HttpCallResult result = await gateway.GetWorkflowContextAsync(ns, workflowId, ct);
                    return BuildToolCallResult(idNode, result);
                }

                case "operation_result":
                {
                    if (!HasExactKeys(argsObj, "namespace", "operation_id") ||
                        !JsonHelpers.TryGetNonBlankString(argsObj, "namespace", out var ns) ||
                        !JsonHelpers.TryGetNonBlankString(argsObj, "operation_id", out var operationId))
                    {
                        return BuildError(idNode, -32602, "Invalid params for operation_result.");
                    }

                    if (gateway is null)
                    {
                        return BuildToolCallResult(idNode, new HttpCallResult(500, new JsonObject { ["error"] = configError }, null, false));
                    }

                    HttpCallResult result = await gateway.GetOperationAsync(ns, operationId, ct);
                    return BuildToolCallResult(idNode, result);
                }

                case "workflow_command":
                {
                    if (!HasExactKeys(argsObj, "command") ||
                        !argsObj.TryGetPropertyValue("command", out JsonNode? cmdNode) ||
                        cmdNode is not JsonObject cmdObj)
                    {
                        return BuildError(idNode, -32602, "Invalid params for workflow_command.");
                    }

                    if (!JsonHelpers.TryGetNonBlankString(cmdObj, "namespace", out var ns))
                    {
                        return BuildError(idNode, -32602, "Invalid params: command.namespace must be a non-blank string.");
                    }

                    if (gateway is null)
                    {
                        return BuildToolCallResult(idNode, new HttpCallResult(500, new JsonObject { ["error"] = configError }, null, false));
                    }

                    HttpCallResult result = await gateway.PostCommandAsync(ns, cmdObj, ct);
                    return BuildToolCallResult(idNode, result);
                }

                default:
                    return BuildError(idNode, -32602, $"Unknown tool '{toolName}'.");
            }
        }

        private GatewayClient? CreateGatewayIfConfigured(out string error)
        {
            if (_productId is Guid explicitGuid && explicitGuid != Guid.Empty)
            {
                error = string.Empty;
                return new GatewayClient(_http, _baseUri, explicitGuid);
            }

            string? envProduct = Environment.GetEnvironmentVariable("BOARD_PRODUCT_ID");
            if (!string.IsNullOrWhiteSpace(envProduct) &&
                Guid.TryParse(envProduct.Trim(), out Guid parsed) &&
                parsed != Guid.Empty)
            {
                error = string.Empty;
                return new GatewayClient(_http, _baseUri, parsed);
            }

            error = "Product GUID is not configured via --product or BOARD_PRODUCT_ID.";
            return null;
        }

        private bool IsReady() => _initializeCompleted && _initializedNotificationReceived;

        private static bool HasExactKeys(JsonObject obj, params string[] allowedKeys)
        {
            if (obj.Count != allowedKeys.Length)
            {
                return false;
            }

            foreach (string key in allowedKeys)
            {
                if (!obj.ContainsKey(key))
                {
                    return false;
                }
            }

            return true;
        }

        private static bool IsValidJsonRpcId(JsonNode? node)
        {
            if (node is null)
            {
                return true;
            }

            if (node is not JsonValue val)
            {
                return false;
            }

            return val.TryGetValue<string>(out _) ||
                   val.TryGetValue<long>(out _) ||
                   val.TryGetValue<double>(out _);
        }

        private static JsonObject BuildToolCallResult(JsonNode? idNode, HttpCallResult httpResult)
        {
            var payload = new JsonObject
            {
                ["status"] = httpResult.Status,
                ["data"] = httpResult.Data.DeepClone()
            };

            var result = new JsonObject
            {
                ["content"] = new JsonArray
                {
                    new JsonObject
                    {
                        ["type"] = "text",
                        ["text"] = payload.ToJsonString(CompactJsonOptions)
                    }
                },
                ["isError"] = httpResult.Status >= 400
            };

            return BuildResult(idNode, result);
        }

        private static JsonObject BuildResult(JsonNode? idNode, JsonObject result)
        {
            return new JsonObject
            {
                ["jsonrpc"] = "2.0",
                ["id"] = idNode,
                ["result"] = result
            };
        }

        private static JsonObject BuildError(JsonNode? idNode, int code, string message)
        {
            return new JsonObject
            {
                ["jsonrpc"] = "2.0",
                ["id"] = idNode,
                ["error"] = new JsonObject
                {
                    ["code"] = code,
                    ["message"] = message
                }
            };
        }
    }
}
