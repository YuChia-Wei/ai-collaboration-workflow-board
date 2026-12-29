using System.Security.Cryptography;
using System.Text;
using SourceObservation.Applications.Sprints;

namespace SprintSources.Http;

internal sealed class TaskAttempts(string folder) : ITaskAttempts
{
    public IDisposable Acquire()
    {
        Directory.CreateDirectory(folder);
        try { return new FileStream(Path.Combine(folder, "task.lock"), FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.None); }
        catch (IOException) { throw new SprintFault("桌面版或 CLI 正在建立 Task，請稍後重新整理。"); }
    }

    private string Marker(string scope, int id, string title)
    {
        var bytes = Encoding.UTF8.GetBytes($"{scope}\n{id}\n{title.ToUpperInvariant()}");
        return Path.Combine(folder, "pending", Convert.ToHexStringLower(SHA256.HashData(bytes)) + ".pending");
    }

    public bool Pending(string scope, int parentId, string title) => File.Exists(Marker(scope, parentId, title));
    public void Start(string scope, int parentId, string title)
    {
        var path = Marker(scope, parentId, title);
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        using var file = new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.None);
        file.WriteByte(1);
        file.Flush(true);
    }
    public void Finish(string scope, int parentId, string title)
    {
        var path = Marker(scope, parentId, title);
        if (File.Exists(path)) File.Delete(path);
    }
}
