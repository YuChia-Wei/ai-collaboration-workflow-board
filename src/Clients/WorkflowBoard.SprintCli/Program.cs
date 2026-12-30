using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;
using SourceObservation.Applications.Sprints;
using SprintSources.Http;

Console.OutputEncoding = new UTF8Encoding(false);
return await SprintCommand.RunAsync(args);

internal static class SprintCommand
{
    private static readonly JsonSerializerOptions Json = new(JsonSerializerDefaults.Web)
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull
    };

    private const string Usage = """
        wb-sprint profile | templates | iterations | show <id> | github
        wb-sprint board [iteration-id] | portfolio  [--area <path>] [--assignee <name>] [--type <type>]
        wb-sprint preview <id> [--template be] [--assign <account>] [--area <path>] [--iteration <path>] [--only dev,test]
        wb-sprint apply <id> --confirm <confirmation> [與 preview 相同的選項]
        可在命令後加 --profile <資料夾>。預設離線模擬。連線與 PAT 請從 Windows 桌面版設定。
        --diagnostics 僅為本次命令記錄操作、HTTP 狀態與耗時，位置為資料夾內的 sprint.log。
        """;

    private static void Print(object value) => Console.WriteLine(JsonSerializer.Serialize(value, Json));

    internal static async Task<int> RunAsync(string[] args)
    {
        if (args is [] or ["--help"] or ["help"]) { Console.WriteLine(Usage); return 0; }
        try
        {
            using var cancel = new CancellationTokenSource();
            Console.CancelKeyPress += (_, e) => { e.Cancel = true; cancel.Cancel(); };
            var token = cancel.Token;
            var values = new Dictionary<string, string>();
            bool diagnostics = false;
            var positional = new List<string>();
            for (int i = 0; i < args.Length; i++)
            {
                var value = args[i];
                if (value == "--diagnostics") { diagnostics = true; continue; }
                if (!value.StartsWith("--", StringComparison.Ordinal)) { positional.Add(value); continue; }
                if (++i >= args.Length || args[i].StartsWith("--", StringComparison.Ordinal) || !values.TryAdd(value, args[i]))
                    throw new SprintFault(Usage);
            }
            string? Take(string name) => values.Remove(name, out var v) ? v : null;
            void Check() { if (values.Count != 0) throw new SprintFault(Usage); }
            var profile = new SprintProfile(Take("--profile") ?? SprintProfile.DefaultFolder);
            profile.Log.Enabled = diagnostics;
            if (positional is ["profile"])
            {
                Check();
                Print(new { profile.Folder, profile.TemplatePath, profile.Azure, profile.GitHub });
                return 0;
            }
            if (positional is ["templates"]) { Check(); Print(profile.Templates()); return 0; }
            if (positional is ["github"]) { Check(); Print(await profile.OpenGitHub().ReadAsync(token)); return 0; }

            var source = profile.OpenAzure();
            if (positional is ["iterations"]) { Check(); Print(await source.IterationsAsync(token)); return 0; }
            if (positional is ["board"] or ["board", _] or ["portfolio"])
            {
                var path = Take("--area")?.Trim() ?? "";
                var who = Take("--assignee")?.Trim() ?? "";
                var kind = Take("--type")?.Trim() ?? "";
                Check();
                IEnumerable<AzureItem> Filter(AzureItem[] rows) => path == "" && who == "" && kind == ""
                    ? rows : rows.Where(new SprintFilterIndex(rows).Predicate(path, who, kind));
                if (positional[0] == "portfolio")
                {
                    Print(new { source.Scope, items = Filter(await source.PortfolioAsync(token)) });
                    return 0;
                }
                var iterations = await source.IterationsAsync(token);
                var sprint = iterations.FirstOrDefault(i => positional.Count == 1 ? i.Current : i.Id == positional[1])
                    ?? throw new SprintFault("未找到迭代。請用 iterations 取得迭代識別。");
                Print(new { source.Scope, sprint, items = Filter(await source.SprintAsync(sprint.Id, token)) });
                return 0;
            }
            if (positional is not ["show" or "preview" or "apply", var raw] || !int.TryParse(raw, out int id) || id <= 0)
                throw new SprintFault(Usage);
            if (positional[0] == "show")
            {
                Check();
                Print(new { source.Scope, parent = await source.InspectAsync(id, token) });
                return 0;
            }

            bool write = positional[0] == "apply";
            var confirmation = write ? Take("--confirm") ?? throw new SprintFault(Usage) : null;
            var templateId = Take("--template") ?? "be";
            var assign = Take("--assign");
            var area = Take("--area");
            var iteration = Take("--iteration");
            var only = Take("--only")?.Split(',', StringSplitOptions.TrimEntries);
            Check();
            var template = profile.Templates().FirstOrDefault(t => t.Id == templateId) ?? throw new SprintFault("查無指定範本。");
            iteration ??= (await source.IterationsAsync(token)).FirstOrDefault(i => i.Current)?.Path;
            TaskFields[] Select(AzureItem parent) =>
                TaskTemplates.Expand(template, parent, iteration ?? parent.Iteration, area, assign, only);
            var service = profile.Tasks(source);
            if (!write)
            {
                var plan = await service.PreviewAsync(id, Select, token);
                Print(plan);
                return 0;
            }
            var results = await service.ApplyAsync(id, Select, confirmation!, token);
            Print(new { source.Scope, parentId = id, results });
            return results.All(r => r.Status is "created" or "existing") ? 0 : 2;
        }
        catch (Exception e)
        {
            Print(new { error = e is SprintFault ? e.Message : "操作失敗。請檢查本機資料及連線，寫入中斷時請先核對來源。", uncertain = e is SprintFault { Uncertain: true } });
            return 1;
        }
    }
}
