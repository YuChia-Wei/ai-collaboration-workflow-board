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
    private static class LoopbackSecurity
    {
        public static bool TryValidateBaseUri(string rawBase, out Uri baseUri, out string? error)
        {
            baseUri = default!;
            error = null;

            if (string.IsNullOrWhiteSpace(rawBase))
            {
                error = "Base URL must not be empty.";
                return false;
            }

            string trimmed = rawBase.Trim();
            if (!Uri.TryCreate(trimmed, UriKind.Absolute, out var candidate))
            {
                error = $"Invalid base URL '{trimmed}'.";
                return false;
            }

            if (HasRawUserInfo(trimmed))
            {
                error = "Userinfo in base URL is forbidden.";
                return false;
            }

            if (!string.IsNullOrEmpty(candidate.Query) || !string.IsNullOrEmpty(candidate.Fragment))
            {
                error = "Base URL must not include a query string or fragment.";
                return false;
            }

            if (!IsAllowedLoopbackUri(candidate, out error))
            {
                return false;
            }

            baseUri = candidate;
            return true;
        }

        public static bool IsAllowedLoopbackUri(Uri uri, out string? error)
        {
            error = null;

            if (!string.Equals(uri.Scheme, Uri.UriSchemeHttp, StringComparison.OrdinalIgnoreCase) &&
                !string.Equals(uri.Scheme, Uri.UriSchemeHttps, StringComparison.OrdinalIgnoreCase))
            {
                error = $"External or non-HTTP scheme '{uri.Scheme}' is forbidden.";
                return false;
            }

            if (!string.IsNullOrEmpty(uri.UserInfo))
            {
                error = "URL userinfo is forbidden.";
                return false;
            }

            string host = uri.DnsSafeHost;
            if (string.IsNullOrEmpty(host))
            {
                error = "URL host is missing.";
                return false;
            }

            if (IPAddress.TryParse(host, out var ip))
            {
                if (!IPAddress.IsLoopback(ip))
                {
                    error = $"Non-loopback IP address '{host}' is forbidden.";
                    return false;
                }
            }
            else if (!string.Equals(host, "localhost", StringComparison.OrdinalIgnoreCase))
            {
                error = $"Non-loopback host '{host}' is forbidden.";
                return false;
            }

            if (!uri.IsLoopback)
            {
                error = $"Non-loopback URI '{uri}' is forbidden.";
                return false;
            }

            return true;
        }

        public static HttpClient CreateProtectedHttpClient(Uri baseUri, string? token)
        {
            var socketsHandler = new SocketsHttpHandler
            {
                AllowAutoRedirect = false,
                UseProxy = false,
                Proxy = null,
                UseCookies = false,
                ConnectTimeout = TimeSpan.FromSeconds(3)
            };

            var guardHandler = new LoopbackTokenGuardHandler(baseUri, token)
            {
                InnerHandler = socketsHandler
            };

            return new HttpClient(guardHandler, disposeHandler: true)
            {
                Timeout = TimeSpan.FromSeconds(3)
            };
        }

        private static bool HasRawUserInfo(string rawUri)
        {
            int schemeSep = rawUri.IndexOf("://", StringComparison.Ordinal);
            if (schemeSep < 0)
            {
                return rawUri.Contains('@');
            }

            int authStart = schemeSep + 3;
            int authEnd = rawUri.IndexOfAny(['/', '?', '#'], authStart);
            string authority = authEnd >= 0 ? rawUri[authStart..authEnd] : rawUri[authStart..];
            return authority.Contains('@');
        }

        private sealed class LoopbackTokenGuardHandler : DelegatingHandler
        {
            private readonly Uri _allowedOrigin;
            private readonly string? _token;

            public LoopbackTokenGuardHandler(Uri allowedOrigin, string? token)
            {
                _allowedOrigin = allowedOrigin;
                _token = token;
            }

            protected override async Task<HttpResponseMessage> SendAsync(
                HttpRequestMessage request,
                CancellationToken cancellationToken)
            {
                request.Headers.Authorization = null;

                Uri? target = request.RequestUri;
                if (target is null || !target.IsAbsoluteUri)
                {
                    throw new InvalidOperationException("Request URI must be absolute.");
                }

                if (!IsAllowedLoopbackUri(target, out var uriError) || HasRawUserInfo(target.OriginalString))
                {
                    throw new InvalidOperationException(uriError ?? "Target URI failed loopback security validation.");
                }

                if (!string.Equals(target.Scheme, _allowedOrigin.Scheme, StringComparison.OrdinalIgnoreCase) ||
                    !string.Equals(target.DnsSafeHost, _allowedOrigin.DnsSafeHost, StringComparison.OrdinalIgnoreCase) ||
                    target.Port != _allowedOrigin.Port)
                {
                    throw new InvalidOperationException("Request origin mismatch; token attachment blocked.");
                }

                if (!string.IsNullOrEmpty(_token))
                {
                    request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", _token);
                }

                HttpResponseMessage response = await base.SendAsync(request, cancellationToken);
                int statusCode = (int)response.StatusCode;
                if (statusCode is >= 300 and < 400)
                {
                    response.Dispose();
                    throw new RedirectBlockedException(statusCode);
                }

                return response;
            }
        }
    }

    private sealed class RedirectBlockedException(int statusCode)
        : InvalidOperationException($"HTTP redirect ({statusCode}) blocked to protect authorization token.")
    {
        public int StatusCode { get; } = statusCode;
    }

    private sealed record HttpCallResult(int Status, JsonNode Data, string? RawBody, bool IsNetworkFailure)
    {
        public bool IsSuccess => Status is >= 200 and < 300;
    }

    private sealed class GatewayClient
    {
        private readonly HttpClient _http;
        private readonly string _gatewayPrefix;
        public string Destination => _gatewayPrefix;

        public GatewayClient(HttpClient http, Uri baseUri, Guid productId)
        {
            _http = http;
            string baseNormalized = baseUri.AbsoluteUri.TrimEnd('/');
            _gatewayPrefix = $"{baseNormalized}/api/local/products/{productId:D}/records/local";
        }

        public Task<HttpCallResult> GetWorkflowContextAsync(string ns, string workflowId, CancellationToken ct)
        {
            string url = $"{_gatewayPrefix}/workflows/{Uri.EscapeDataString(workflowId)}/context?namespace={Uri.EscapeDataString(ns)}";
            return SendAsync(HttpMethod.Get, url, null, ct);
        }

        public Task<HttpCallResult> ListWorkflowsAsync(string ns, string? externalLink, CancellationToken ct)
        {
            var sb = new StringBuilder();
            sb.Append(_gatewayPrefix);
            sb.Append("/workflows?namespace=");
            sb.Append(Uri.EscapeDataString(ns));
            if (externalLink is not null)
            {
                sb.Append("&external_link=");
                sb.Append(Uri.EscapeDataString(externalLink));
            }

            return SendAsync(HttpMethod.Get, sb.ToString(), null, ct);
        }

        public Task<HttpCallResult> GetOperationAsync(string ns, string operationId, CancellationToken ct)
        {
            string url = $"{_gatewayPrefix}/operations/{Uri.EscapeDataString(operationId)}?namespace={Uri.EscapeDataString(ns)}";
            return SendAsync(HttpMethod.Get, url, null, ct);
        }

        public Task<HttpCallResult> ExportAsync(string ns, CancellationToken ct)
        {
            string url = $"{_gatewayPrefix}/export?namespace={Uri.EscapeDataString(ns)}";
            return SendAsync(HttpMethod.Get, url, null, ct);
        }

        public Task<HttpCallResult> PostCommandAsync(string ns, JsonObject command, CancellationToken ct)
        {
            string url = $"{_gatewayPrefix}/commands?namespace={Uri.EscapeDataString(ns)}";
            string body = command.ToJsonString(CompactJsonOptions);
            return SendAsync(HttpMethod.Post, url, body, ct);
        }

        private async Task<HttpCallResult> SendAsync(
            HttpMethod method,
            string url,
            string? jsonBody,
            CancellationToken ct)
        {
            try
            {
                using var request = new HttpRequestMessage(method, url);
                if (jsonBody is not null)
                {
                    request.Content = new StringContent(jsonBody, Encoding.UTF8, "application/json");
                }

                using HttpResponseMessage response = await _http.SendAsync(request, HttpCompletionOption.ResponseContentRead, ct);
                int status = (int)response.StatusCode;
                string rawBody = await response.Content.ReadAsStringAsync(ct);

                JsonNode data = ParseResponseData(rawBody);
                return new HttpCallResult(status, data, rawBody, IsNetworkFailure: false);
            }
            catch (RedirectBlockedException ex)
            {
                return new HttpCallResult(
                    502,
                    new JsonObject
                    {
                        ["error"] = "redirect_blocked",
                        ["detail"] = ex.Message,
                        ["redirect_status"] = ex.StatusCode
                    },
                    null,
                    IsNetworkFailure: true);
            }
            catch (OperationCanceledException) when (!ct.IsCancellationRequested)
            {
                return new HttpCallResult(
                    504,
                    new JsonObject
                    {
                        ["error"] = "request_timeout",
                        ["detail"] = "HTTP request timed out after 3 seconds."
                    },
                    null,
                    IsNetworkFailure: true);
            }
            catch (Exception ex) when (ex is HttpRequestException or InvalidOperationException or IOException)
            {
                return new HttpCallResult(
                    503,
                    new JsonObject
                    {
                        ["error"] = "network_error",
                        ["detail"] = ex.Message
                    },
                    null,
                    IsNetworkFailure: true);
            }
        }

        private static JsonNode ParseResponseData(string rawBody)
        {
            if (string.IsNullOrWhiteSpace(rawBody))
            {
                return new JsonObject();
            }

            try
            {
                return JsonNode.Parse(rawBody, documentOptions: StrictJsonDocumentOptions) ?? new JsonObject();
            }
            catch (JsonException)
            {
                return new JsonObject
                {
                    ["raw"] = rawBody
                };
            }
        }
    }
}
