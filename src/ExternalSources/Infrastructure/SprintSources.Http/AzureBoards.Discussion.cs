using System.Net;
using System.Text;
using System.Text.Json;
using SourceObservation.Applications.Sprints;

namespace SprintSources.Http;

internal sealed partial class AzureBoards
{
    public async Task<CommentPage> CommentsAsync(int id, string? cursor, CancellationToken token)
    {
        if (id <= 0 || cursor?.Length > 1024) throw ProviderHttp.Invalid();
        // Ignore nextPage. Only send credentials to a URL built from this connection.
        var query = $"_apis/wit/workitems/{id}/comments?$top=20&order=desc&includeDeleted=false";
        if (cursor != null) query += "&continuationToken=" + Uri.EscapeDataString(cursor);
        var version = settings.Version + (settings.Version == "7.1" ? "-preview.4" : "-preview.3");
        var response = await Send(SprintOperation.AzureComments, query, token, version: version);
        var rows = response.At("comments").Rows();
        var comments = new List<AzureComment>();
        foreach (var row in rows)
        {
            if (row.Positive("workItemId") != id || comments.Count >= 20) throw ProviderHttp.Invalid();
            if (row.At("isDeleted").ValueKind == JsonValueKind.True) continue;
            comments.Add(new(PlainText(row.At("createdBy").Text("displayName"), 256),
                PlainText(row.Text("createdDate"), 64), PlainText(row.Text("text"), 8192)));
        }
        var next = response.Text("continuationToken");
        if (next.Length > 1024 || next == cursor) throw ProviderHttp.Invalid();
        return new([.. comments], next.Length == 0 ? null : next);
    }

    // A bounded text projection for native text controls. Never evaluate markup, URLs or images.
    private static string PlainText(string source, int limit = 32768)
    {
        var result = new StringBuilder(Math.Min(source.Length, limit));
        int i = 0;
        for (; i < source.Length && result.Length < limit; i++)
        {
            char c = source[i];
            if (c == '<' && i + 1 < source.Length &&
                (char.IsAsciiLetter(source[i + 1]) || source[i + 1] is '/' or '!'))
            {
                var end = source.IndexOf('>', i + 1);
                if (end < 0)
                {
                    result.Append(source.AsSpan(i, Math.Min(source.Length - i, limit - result.Length)));
                    break;
                }
                var tag = source.AsSpan(i + 1, end - i - 1).TrimStart('/');
                int split = tag.IndexOfAny(" /\t\r\n");
                if (split >= 0) tag = tag[..split];
                if (tag.Length <= 6 && tag.ToString().ToLowerInvariant() is "br" or "p" or "div" or "li" or "tr" or "hr" or "pre" or "h1" or "h2" or "h3"
                    && result.Length > 0 && result[^1] != '\n') result.Append('\n');
                i = end;
            }
            else if (!char.IsControl(c) || c is '\n' or '\t') result.Append(c);
        }
        if (result.Length > 0 && char.IsHighSurrogate(result[^1])) result.Length--;
        var text = WebUtility.HtmlDecode(result.ToString()).Replace('\u00a0', ' ').Trim();
        return i < source.Length && result.Length >= limit - 1 ? text + "…（已截短）" : text;
    }
}
