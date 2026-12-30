using System.Diagnostics;
using System.Net;
using System.Text.Json;
using SourceObservation.Applications.Sprints;

namespace SprintSources.Http;

internal static class ProviderHttp
{
    // A PAT must never be forwarded to a sign-in page or a destination supplied by a response.
    internal static readonly HttpClient Client = new(new SocketsHttpHandler
    {
        AllowAutoRedirect = false,
        UseCookies = false,
        ConnectTimeout = TimeSpan.FromSeconds(10),
        PooledConnectionLifetime = TimeSpan.FromMinutes(5),
        MaxConnectionsPerServer = 4
    }) { Timeout = TimeSpan.FromSeconds(30), MaxResponseContentBufferSize = 8 * 1024 * 1024 };

    internal static async Task<JsonElement> SendAsync(HttpClient client, HttpRequestMessage request,
        CancellationToken token, SprintOperation operation, SprintLog? log)
    {
        var mutation = operation is SprintOperation.AzureCreate or SprintOperation.AzureMove or SprintOperation.AzureOrder;
        var start = Stopwatch.GetTimestamp();
        HttpStatusCode? status = null;
        using (request)
        try
        {
            using var response = await client.SendAsync(request, token);
            status = response.StatusCode;
            var code = (int)response.StatusCode;
            if (!response.IsSuccessStatusCode)
            {
                var reason = code switch
                {
                    401 or 403 when operation is SprintOperation.AzureProjects or SprintOperation.AzureTeams =>
                        "請核對 PAT 有效期限與讀取清單權限。專案名稱也可手動輸入。",
                    401 or 403 => "請核對 PAT、有效期限及讀寫權限。",
                    407 => "Proxy 需要驗證，請確認公司網路設定。",
                    404 => "請核對集合網址、專案、迭代來源、單號及 API 版本。",
                    400 or 422 => "請核對父子關聯、必填欄位、指派人、Area 與迭代。",
                    429 => "請求過於頻繁，請稍後再試。",
                    >= 300 and < 400 => "拒絕轉址。請確認 API 集合網址與驗證方式。",
                    _ => "請檢查伺服器狀態與設定。"
                };
                throw new SprintFault($"HTTP {code} · {reason}", mutation && (code >= 500 || code == 408), code);
            }
            using var stream = await response.Content.ReadAsStreamAsync(token);
            var value = await JsonSerializer.DeserializeAsync<JsonElement>(stream, cancellationToken: token);
            log?.Record(operation, start, status);
            return value;
        }
        catch (SprintFault e)
        {
            log?.Record(operation, start, status, e);
            throw;
        }
        catch (Exception e) when (e is HttpRequestException or OperationCanceledException or IOException or JsonException)
        {
            log?.Record(operation, start, status, e);
            throw new SprintFault(mutation ? "未收到有效的寫入結果，請先核對來源。" :
                "無法取得有效的來源回覆，請檢查網路、HTTPS 憑證、PAT 及 API 版本。", mutation);
        }
    }

    internal static JsonElement At(this JsonElement node, string name) =>
        node.ValueKind == JsonValueKind.Object && node.TryGetProperty(name, out var item) ? item : default;
    internal static string Text(this JsonElement node, string name) =>
        node.At(name) is { ValueKind: JsonValueKind.String } value ? value.GetString()! : "";
    internal static string Required(this JsonElement node, string name) =>
        node.Text(name) is { Length: > 0 } text ? text : throw Invalid();
    internal static int Positive(this JsonElement node, string name = "id") =>
        node.At(name) is { ValueKind: JsonValueKind.Number } value && value.TryGetInt32(out int n) && n > 0 ? n : throw Invalid();
    internal static JsonElement.ArrayEnumerator Rows(this JsonElement node) =>
        node.ValueKind == JsonValueKind.Array ? node.EnumerateArray() : throw Invalid();
    internal static SprintFault Invalid() => new("來源資料不完整，無法安全判定項目或欄位。");
}
