using ProductBacklog.Domains;

namespace ProductBacklog.Applications;

public sealed record BacklogOperation(Guid ProductId, Guid OperationId, int ExpectedRevision, string Actor, BacklogChange Change);
public sealed record BacklogReceipt(Guid ProductId, Guid OperationId, bool Accepted, int Revision, int Status, string? Error);

public interface IProductBacklog : ProductPlanning.Applications.IPlanningRepository
{
    Backlog Get(Guid productId);
    BacklogReceipt? FindReceipt(Guid productId, Guid operationId);
    BacklogReceipt Execute(BacklogOperation operation, DateTimeOffset at);
}
