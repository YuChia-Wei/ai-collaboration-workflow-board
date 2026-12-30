using System.Net.Http.Json;
using System.Text;
using System.Text.Json;
using SourceObservation.Applications.Sprints;

namespace SprintSources.Http;

internal sealed partial class AzureBoards
{
    private const string ParentRelation = "System.LinkTypes.Hierarchy-Reverse";

    public async Task<string[]> StatesAsync(string type, CancellationToken token)
    {
        if (string.IsNullOrWhiteSpace(type) || type.Length > 256 || type is "." or ".." ||
            type.IndexOfAny(['/', '\\', '%', '#', '?']) >= 0 || type.Any(char.IsControl)) throw ProviderHttp.Invalid();
        var path = $"_apis/wit/workitemtypes/{Uri.EscapeDataString(type)}/states";
        var data = await Send(SprintOperation.AzureStates, path, token);
        return data.At("value").Rows().Select(x => x.Required("name")).Distinct().Take(128).ToArray();
    }

    private async Task<JsonElement> RecheckAsync(AzureItem item, CancellationToken token)
    {
        if (item.Id <= 0) throw ProviderHttp.Invalid();
        var current = await Send(SprintOperation.AzureParent, $"_apis/wit/workitems/{item.Id}?$expand=Relations", token);
        SprintMoves.Check(item, ReadItem(current));
        return current;
    }

    private async Task<string> VerifyIterationAsync(Iteration iteration, CancellationToken token)
    {
        if (Guid.TryParse(iteration.Id, out var id) &&
            (await IterationsAsync(token)).Any(i => i.Id == id.ToString() && i.Path == iteration.Path) &&
            iteration.Path.Split('\\')[0].Equals(settings.Project, StringComparison.OrdinalIgnoreCase)) return id.ToString();
        throw new SprintFault(SprintMoves.Conflict);
    }

    public async Task MoveAsync(AzureItem before, SprintMove move, CancellationToken token)
    {
        if (!CanWrite) throw new SprintFault("此連線為唯讀。");
        SprintMoves.Validate(before, move);
        if (move is SetOrder order)
        {
            await ReorderAsync(before, order, token);
            return;
        }

        var current = await RecheckAsync(before, token);
        var patch = new List<object> { new { op = "test", path = "/rev", value = before.Revision } };
        switch (move)
        {
            case SetState state:
                patch.Add(new { op = "add", path = "/fields/System.State", value = state.State });
                break;
            case SetIteration target:
                await VerifyIterationAsync(target.Iteration, token);
                patch.Add(new { op = "add", path = "/fields/System.IterationPath", value = target.Iteration.Path });
                break;
            case SetParent parent:
                RemovePreviousParent(current, before, patch);
                if (parent.Target is { } next)
                {
                    await RecheckAsync(next, token);
                    var url = new Uri(_root, $"_apis/wit/workItems/{next.Id}").AbsoluteUri;
                    patch.Add(new { op = "add", path = "/relations/-", value = new { rel = ParentRelation, url } });
                }
                break;
            default: throw ProviderHttp.Invalid();
        }

        string json = JsonSerializer.Serialize(patch);
        string path = $"_apis/wit/workitems/{before.Id}";
        StringContent Body() => new(json, Encoding.UTF8, "application/json-patch+json");
        var check = await Send(SprintOperation.AzureValidateMove, path + "?validateOnly=true", token, Body(), method: HttpMethod.Patch);
        if (check.Positive() != before.Id) throw ProviderHttp.Invalid();
        var result = await Send(SprintOperation.AzureMove, path, token, Body(), method: HttpMethod.Patch);
        if (result.At("id").ValueKind != JsonValueKind.Number || !result.At("id").TryGetInt32(out var id) || id != before.Id)
            throw new SprintFault("無法確認寫入結果，請重新整理並核對來源。", true);
    }

    private static void RemovePreviousParent(JsonElement current, AzureItem before, List<object> patch)
    {
        int? found = null;
        if (current.At("relations").ValueKind is not (JsonValueKind.Undefined or JsonValueKind.Null))
        {
            int index = -1;
            foreach (var link in current.At("relations").Rows())
            {
                index++;
                if (link.Required("rel") != ParentRelation) continue;
                if (found != null || !Uri.TryCreate(link.Required("url"), UriKind.Absolute, out var existing) ||
                    !int.TryParse(existing.Segments.LastOrDefault()?.TrimEnd('/'), out var id) || id != before.Parent)
                    throw new SprintFault(SprintMoves.Conflict);
                found = index;
            }
        }
        if (found == null && before.Parent != null) throw new SprintFault(SprintMoves.Conflict);
        if (found != null) patch.Add(new { op = "remove", path = $"/relations/{found}" });
    }

    private async Task ReorderAsync(AzureItem before, SetOrder order, CancellationToken token)
    {
        var id = await VerifyIterationAsync(order.Iteration, token);
        var rows = await ProjectSprintAsync(Guid.Parse(id), token, requireRank: true);
        var (previousId, nextId) = SprintMoves.Position(before, order, rows);
        var path = (_team.Length == 0 ? "" : _team + "/") + $"_apis/work/iterations/{id}/workitemsorder";
        var body = JsonContent.Create(new { parentId = before.Parent ?? 0, previousId, nextId, ids = new[] { before.Id } });
        // Azure's ordering API has no revision test or validateOnly. Recheck the complete sequence immediately before PATCH.
        var result = await Send(SprintOperation.AzureOrder, path, token, body, method: HttpMethod.Patch);
        if (result.At("value").ValueKind != JsonValueKind.Array ||
            !result.At("value").Rows().Any(x => x.At("id").ValueKind == JsonValueKind.Number && x.At("id").TryGetInt32(out var n) && n == before.Id))
            throw new SprintFault("無法確認排序結果，請重新整理並核對來源。", true);
    }
}
