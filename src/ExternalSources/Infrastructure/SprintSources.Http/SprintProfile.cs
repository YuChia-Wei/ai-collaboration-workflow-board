using System.Security.Cryptography;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Unicode;
using System.Text.Json;
using System.Text.Json.Serialization;
using SourceObservation.Applications.Sprints;

namespace SprintSources.Http;

public sealed record AzureSettings(string Mode = "Mock", string Collection = "", string Project = "",
    string Team = "", string Version = "7.0", bool Saved = false)
{
    public Uri Root()
    {
        if (!Segment(Project) || (Team != "" && !Segment(Team))) throw new SprintFault("請確認專案名稱與迭代來源。");
        return CollectionRoot();
    }

    internal Uri CollectionRoot()
    {
        if (Mode is not ("ReadOnly" or "Write") || Version is not ("6.0" or "7.0" or "7.1") ||
            !Uri.TryCreate(Collection, UriKind.Absolute, out var uri) || uri.Scheme != "https" ||
            uri.UserInfo.Length != 0 || uri.Query.Length != 0 || uri.Fragment.Length != 0 ||
            Collection.Contains('\\') || Collection.Any(char.IsControl) ||
            uri.Segments.Any(s => Uri.UnescapeDataString(s.Trim('/')).Equals("_apis", StringComparison.OrdinalIgnoreCase)))
            throw new SprintFault("請填寫 HTTPS 集合網址及 API 版本。網址不可含帳密、_apis 或查詢。");
        return new Uri(uri.AbsoluteUri.TrimEnd('/') + "/");
    }

    internal static bool Segment(string value) => !string.IsNullOrWhiteSpace(value) && value is not ("." or "..") &&
        !value.Any(c => c is '/' or '\\' || char.IsControl(c));
}

public sealed record GitHubSettings(string Mode = "Mock", string Repository = "", string ProjectUrl = "",
    string StatusField = "Status", string IterationField = "Iteration", bool Saved = false)
{
    public (string? Kind, string? Login, int Number) Check()
    {
        static bool Valid(string s) => s.Length > 0 && s is not ("." or "..") &&
            s.All(c => char.IsAsciiLetterOrDigit(c) || c is '-' or '_' or '.');
        if (Mode != "ReadOnly" || Repository?.Split('/') is not [var owner, var name] || !Valid(owner) || !Valid(name))
            throw new SprintFault("請以 owner/repository 填寫 GitHub 儲存庫。");
        if (string.IsNullOrWhiteSpace(ProjectUrl)) return (null, null, 0);
        if (Uri.TryCreate(ProjectUrl, UriKind.Absolute, out var url) && url.GetLeftPart(UriPartial.Authority) == "https://github.com" &&
            url.UserInfo.Length == 0 && url.Query.Length == 0 && url.Fragment.Length == 0 &&
            url.AbsolutePath.Split('/', StringSplitOptions.RemoveEmptyEntries) is [var kind, var login, "projects", var number, ..] &&
            kind is "orgs" or "users" && Valid(login) && int.TryParse(number, out int id) && id > 0 &&
            !string.IsNullOrWhiteSpace(StatusField) && !string.IsNullOrWhiteSpace(IterationField))
            return (kind == "orgs" ? "organization" : "user", login, id);
        throw new SprintFault("請填 GitHub 組織或使用者的 Project 網址（不含帳密、查詢或片段）和狀態、迭代欄名，或留空 Project 網址。");
    }
}

public sealed class SprintProfile(string directory)
{
    internal static readonly JsonSerializerOptions Json = new(JsonSerializerDefaults.Web)
    {
        WriteIndented = true,
        Encoder = JavaScriptEncoder.Create(UnicodeRanges.All),
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow
    };

    public string Folder { get; } = LocalFolder(directory);
    private static string LocalFolder(string directory)
    {
        var path = Path.GetFullPath(directory);
        if (OperatingSystem.IsWindows() && path.StartsWith(@"\\", StringComparison.Ordinal))
            throw new SprintFault("外部 Sprint 資料夾請使用本機磁碟。");
        return path;
    }
    public SprintLog Log { get; } = new(Path.GetFullPath(directory));

    public static string DefaultFolder
    {
        get
        {
            var root = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData,
                Environment.SpecialFolderOption.DoNotVerify);
            if (string.IsNullOrWhiteSpace(root)) throw new SprintFault("無法取得本機資料路徑。");
            return Path.Combine(root, "WorkflowBoard", "Sprints");
        }
    }

    public AzureSettings Azure => Read<AzureSettings>("azure.json") ?? new();
    public GitHubSettings GitHub => Read<GitHubSettings>("github.json") ?? new();
    public string TemplatePath => Path.Combine(Folder, "templates.json");

    public TaskTemplate[] Templates()
    {
        if (!File.Exists(TemplatePath))
        {
            using var input = typeof(SprintProfile).Assembly.GetManifestResourceStream("SprintTemplates.json")!;
            using var reader = new StreamReader(input);
            AtomicFile.Write(TemplatePath, Encoding.UTF8.GetBytes(reader.ReadToEnd()), false);
        }
        var templates = Read<TaskTemplate[]>("templates.json") ?? [];
        TaskTemplates.Check(templates);
        return templates;
    }

    public void SaveTemplates(string json) => Write("templates.json", ParseTemplates(json));

    public static string FormatTemplates(TaskTemplate[] draft) => JsonSerializer.Serialize(draft, Json);

    public static TaskTemplate[] ParseTemplates(string json)
    {
        try
        {
            var items = JsonSerializer.Deserialize<TaskTemplate[]>(json, Json) ?? [];
            TaskTemplates.Check(items);
            return items;
        }
        catch (JsonException e)
        {
            throw new SprintFault($"請檢查範本 JSON，第 {e.LineNumber + 1} 行的欄位或格式有誤。");
        }
    }

    public string TemplateText()
    {
        if (!File.Exists(TemplatePath)) _ = Templates();
        return File.ReadAllText(TemplatePath);
    }

    // The workspace owns this dictionary. A new process or independently opened folder
    // gets a different instance. Keep logs and their opt-in flag local to each view.
    private sealed class SessionToken(string scope, string version, string token)
    {
        public object Stamp { get; } = new();
        public string Scope { get; } = scope;
        public string Version { get; } = version;
        public string Value { get; } = token;
    }
    private System.Collections.Concurrent.ConcurrentDictionary<string, SessionToken> Session { get; init; } = new();
    public SprintProfile ForWindow() => new(Folder) { Session = Session, Credentials = Credentials };
    public bool HasSession(bool github) => Session.ContainsKey(github ? "github" : "azure");
    public void ClearSession(bool github) => Session.TryRemove(github ? "github" : "azure", out _);
    internal ISprintCredentials Credentials { get; init; } = new WindowsCredentials();
    public bool Remembered(bool github) => github ? GitHub.Saved : Azure.Saved;
    private string Target(string key) => "WorkflowBoard/Sprints/" + key + "/" + Convert.ToHexStringLower(
        SHA256.HashData(Encoding.UTF8.GetBytes(Path.TrimEndingDirectorySeparator(Folder).ToUpperInvariant())));

    private static string Binding(AzureSettings settings) =>
        JsonSerializer.Serialize(new { root = settings.Root().AbsoluteUri, settings.Project, settings.Team, settings.Mode });

    private static string Binding(GitHubSettings settings)
    {
        var (kind, login, number) = settings.Check();
        return JsonSerializer.Serialize(new { settings.Repository, kind, login, number });
    }

    public void Save(AzureSettings settings, string pat = "", bool remember = false)
    {
        if (settings.Mode != "Mock")
        {
            SaveToken("azure", Binding(settings), pat, remember, settings.Version);
        }
        else
        {
            // Do not persist unvalidated form input when the connection is disabled.
            settings = Azure with { Mode = "Mock", Team = "" };
            Forget("azure");
        }
        Write("azure.json", settings with { Saved = settings.Mode != "Mock" && remember });
    }

    public void Save(GitHubSettings settings, string pat = "", bool remember = false)
    {
        if (settings.Mode != "Mock")
        {
            SaveToken("github", Binding(settings), pat, remember);
        }
        else
        {
            settings = GitHub with { Mode = "Mock" };
            Forget("github");
        }
        Write("github.json", settings with { Saved = settings.Mode != "Mock" && remember });
    }

    private string AzureToken(AzureSettings settings, out Func<bool> current, out Func<string>? sessionPat)
    {
        var binding = Binding(settings);
        if (Session.TryGetValue("azure", out var old) &&
            (settings.Saved || old.Scope != binding || old.Version != settings.Version))
            Session.TryRemove(new KeyValuePair<string, SessionToken>("azure", old));
        var stamp = Session.GetValueOrDefault("azure")?.Stamp;
        var token = Token("azure", binding, settings.Version);
        sessionPat = settings.Saved ? null : () =>
            Session.TryGetValue("azure", out var live) && ReferenceEquals(stamp, live.Stamp)
                ? live.Value : throw new SprintFault("本次連線已變更，請重新整理。");
        current = () =>
        {
            var cached = Session.GetValueOrDefault("azure");
            if (!ReferenceEquals(stamp, cached?.Stamp)) return false;
            if (Azure == settings) return true;
            if (cached != null) Session.TryRemove(new KeyValuePair<string, SessionToken>("azure", cached));
            return false;
        };
        return token;
    }

    public Task<AzureChoice[]> CalendarsAsync(CancellationToken token)
    {
        var settings = Azure;
        var pat = AzureToken(settings, out var current, out _);
        return AzureDirectory.ListAsync(settings, pat, null, ProviderHttp.Client, Log, token, current);
    }

    public IAzureSprintBoard OpenAzure(string? calendar = null)
    {
        var settings = Azure;
        if (settings.Mode == "Mock") { ClearSession(false); Log.Record(SprintOperation.AzureMock); return new SampleAzure(this); }
        var pat = AzureToken(settings, out var current, out var sessionPat);
        var selected = calendar == null ? settings : settings with { Team = calendar };
        // Do not leave a copy of the PAT or Basic header in a second open window after logout.
        return new AzureBoards(selected, settings.Saved ? pat : "", ProviderHttp.Client, Log, current,
            projectQuery: calendar != null, sessionPat: sessionPat);
    }

    public async Task<int> TestAzureAsync(AzureSettings draft, string pat, CancellationToken token)
    {
        draft.Root();
        if (pat.Length == 0)
        {
            var saved = Azure;
            if (saved.Mode == "Mock" || saved.Version != draft.Version || Binding(saved) != Binding(draft))
                throw new SprintFault("設定已變更，請重新輸入 PAT。");
            pat = Token("azure", Binding(draft), draft.Version);
        }
        if (pat.Length > 1024 || pat.Any(c => c < 33 || c > 126))
            throw new SprintFault("請輸入有效的 PAT，不含空白或換行。");
        var read = new AzureBoards(draft with { Mode = "ReadOnly" }, pat, ProviderHttp.Client, Log);
        return (await read.IterationsAsync(token)).Length;
    }

    public IGitHubBoards OpenGitHub()
    {
        var settings = GitHub;
        if (settings.Mode == "Mock") { ClearSession(true); Log.Record(SprintOperation.GitHubMock); return new SampleGitHub(); }
        var binding = Binding(settings);
        if (Session.TryGetValue("github", out var old) && (settings.Saved || old.Scope != binding))
            Session.TryRemove(new KeyValuePair<string, SessionToken>("github", old));
        var stamp = Session.GetValueOrDefault("github")?.Stamp;
        return new GitHubBoards(settings, Token("github", binding), ProviderHttp.Client, Log,
            () => GitHub == settings && ReferenceEquals(stamp, Session.GetValueOrDefault("github")?.Stamp));
    }

    public async Task MoveAsync(IAzureSprintBoard source, AzureItem before, SprintMove move, CancellationToken token)
    {
        using var file = new TaskAttempts(Folder).Acquire();
        await source.MoveAsync(before, move, token);
    }

    public QuickTasks Tasks(IAzureBoards source) => new(source, new TaskAttempts(Folder));

    internal T? Read<T>(string name) where T : class
    {
        var path = Path.Combine(Folder, name);
        try
        {
            using var input = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read | FileShare.Delete);
            if (input.Length > 4_000_000) throw new SprintFault($"{name} 超過大小限制。");
            return JsonSerializer.Deserialize<T>(input, Json) ?? throw new JsonException();
        }
        catch (Exception error) when (error is FileNotFoundException or DirectoryNotFoundException) { return null; }
        catch (JsonException) { throw new SprintFault($"無法解析 {name}，請檢查 JSON 格式及欄位名稱。"); }
    }

    internal void Write<T>(string name, T value) =>
        AtomicFile.Write(Path.Combine(Folder, name), JsonSerializer.SerializeToUtf8Bytes(value, Json));

    private void Forget(string key)
    {
        Session.TryRemove(key, out _);
        if (Remembered(key == "github")) Credentials.Remove(Target(key));
    }

    private void SaveToken(string key, string scope, string pat, bool remember, string version = "")
    {
        if (string.IsNullOrEmpty(pat))
        {
            if (key == "azure" && Azure.Version != version)
                throw new SprintFault("變更 API 版本後請重新輸入 PAT。");
            pat = Token(key, scope, version);
        }
        if (pat.Length > 1024 || pat.Any(c => c < 33 || c > 126))
            throw new SprintFault("請輸入有效的 PAT，不含空白或換行。");
        if (!remember)
        {
            Forget(key);
            Session[key] = new(scope, version, pat);
            return;
        }
        Credentials.Save(Target(key), scope, pat);
        Session.TryRemove(key, out _);
    }

    private string Token(string key, string scope, string version = "")
    {
        if (Session.TryGetValue(key, out var current) && current.Scope == scope && current.Version == version) return current.Value;
        const string missing = "請在桌面版的連線設定中輸入 PAT。切換專案、網址、版本或讀寫模式後需要重新輸入。CLI 需先勾選保存在 Windows 認證管理員。";
        if (!Remembered(key == "github")) throw new SprintFault(missing);
        return Credentials.Read(Target(key), scope) ?? throw new SprintFault(missing);
    }
}

internal static class AtomicFile
{
    public static void Write(string path, byte[] data, bool overwrite = true)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        var next = path + "." + Guid.NewGuid().ToString("N");
        try
        {
            using (var output = new FileStream(next, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            {
                output.Write(data);
                output.Flush(true);
            }
            File.Move(next, path, overwrite);
        }
        catch (IOException) when (!overwrite && File.Exists(path)) { }
        finally { File.Delete(next); }
    }
}
