using System.Diagnostics;
using System.Net;
using System.Text.Json;

namespace SprintSources.Http;

// Only fixed operation names, numeric outcomes and framework error categories enter the log.
// Never accept a request URL, exception message, headers, issue content or request/response body.
internal enum SprintOperation
{
    AzureMock, GitHubMock, AzureIterations, AzureSprint, AzureBatch, AzureParent, AzureValidate, AzureCreate,
    AzureMissingTaskId, GitHubIssues, GitHubProject, AzureProjects, AzureTeams, AzureQuery, AzureComments,
    AzureStates, AzureValidateMove, AzureMove, AzureOrder
}

public sealed class SprintLog
{
    private const int Limit = 256 * 1024;
    private static readonly Lock Gate = new();
    public string FilePath { get; }
    public bool Enabled { get; set; }
    public bool WriteFailed { get; private set; }

    internal SprintLog(string folder) => FilePath = Path.Combine(folder, "sprint.log");

    internal void Record(SprintOperation operation, long start = 0, HttpStatusCode? status = null, Exception? error = null)
    {
        if (!Enabled) return;
        try
        {
            var result = error switch
            {
                HttpRequestException http => http.HttpRequestError.ToString(),
                OperationCanceledException => "TimeoutOrCancelled",
                JsonException => "InvalidJson",
                IOException => "IO",
                null => "OK",
                _ => "Failed"
            };
            var line = JsonSerializer.Serialize(new
            {
                utc = DateTime.UtcNow, operation = operation.ToString(), http = (int?)status,
                ms = start == 0 ? 0 : (long)Stopwatch.GetElapsedTime(start).TotalMilliseconds, result
            });
            lock (Gate)
            {
                Directory.CreateDirectory(Path.GetDirectoryName(FilePath)!);
                if (File.Exists(FilePath) && new FileInfo(FilePath).Length >= Limit)
                    File.Move(FilePath, FilePath + ".1", true);
                File.AppendAllText(FilePath, line + Environment.NewLine);
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            // Logging must never turn a confirmed remote creation into an apparent failure.
            WriteFailed = true;
        }
    }
}
