namespace SourceObservation.Applications.Sprints;

// A live view of one external project. These IDs do not identify local backlog cards.
public sealed record Iteration(string Id, string Name, string Path, bool Current, string? Start = null, string? Finish = null);
public sealed record AzureItem(int Id, int Revision, string Type, string Title, string State,
    string AssignedTo, string Iteration, string Area, string Tags = "", int? Parent = null, string? AssignedName = null);
public sealed record AzureParent(AzureItem Item, AzureItem[] Children);
public sealed record GitHubIssue(string Id, int Number, string Title, string State, string Assignees,
    string? ProjectStatus, string? Iteration, string Url, bool InProject);
public sealed record GitHubBoard(string Repository, string? Project, GitHubIssue[] Issues, bool Partial);

public interface IAzureBoards
{
    string Scope { get; }
    bool CanWrite { get; }
    Task<Iteration[]> IterationsAsync(CancellationToken token);
    Task<AzureItem[]> SprintAsync(string iterationId, CancellationToken token);
    Task<AzureItem[]> PortfolioAsync(CancellationToken token);
    Task<AzureParent> InspectAsync(int id, CancellationToken token);
    Task<AzureParent> ParentAsync(int id, CancellationToken token);
    Task ValidateAsync(int parentId, TaskFields task, CancellationToken token);
    Task<int> CreateAsync(int parentId, TaskFields task, CancellationToken token);
}

public sealed record AzureCard(AzureParent Parent, string Description, string ReproSteps, string AcceptanceCriteria);
public sealed record AzureComment(string Author, string Created, string Text);
public sealed record CommentPage(AzureComment[] Comments, string? Next);

public interface IAzureSprintBoard : IAzureBoards
{
    Task<string[]> StatesAsync(string type, CancellationToken token);
    Task MoveAsync(AzureItem before, SprintMove move, CancellationToken token);
    Task<AzureCard> CardAsync(int id, CancellationToken token);
    Task<CommentPage> CommentsAsync(int id, string? cursor, CancellationToken token);
}

public interface IGitHubBoards
{
    Task<GitHubBoard> ReadAsync(CancellationToken token);
}

public sealed class SprintFault(string message, bool uncertain = false, int? httpStatus = null) : Exception(message)
{
    public int? HttpStatus { get; } = httpStatus;
    public bool Uncertain { get; } = uncertain;
}

public sealed record TemplateTask(string Key, string Title, string Tags = "", string? AssignedTo = null,
    decimal? RemainingWork = null, string? Activity = null, string? Description = null);
public sealed record TaskTemplate(string Id, string Name, string[] ParentTypes, TemplateTask[] Tasks);
public sealed record TaskFields(string Key, string Title, string Tags, string AssignedTo, string Iteration,
    string Area, decimal? RemainingWork, string? Activity, string? Description);
public sealed record PlannedTask(TaskFields Fields, int? ExistingId, bool NeedsReview);
public sealed record TaskPlan(string Scope, AzureItem Parent, PlannedTask[] Tasks, string Confirmation, bool CanWrite);
public sealed record TaskResult(string Key, string Title, string Status, int? Id, string? Message = null);

// Do not rely on one desktop process to guard an operation also invoked by the CLI.
public interface ITaskAttempts
{
    IDisposable Acquire();
    bool Pending(string scope, int parentId, string title);
    void Start(string scope, int parentId, string title);
    void Finish(string scope, int parentId, string title);
}
