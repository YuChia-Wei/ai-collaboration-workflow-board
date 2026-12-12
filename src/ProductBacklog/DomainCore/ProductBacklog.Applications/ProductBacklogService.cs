using ProductBacklog.Domains;

namespace ProductBacklog.Applications;

public sealed class ProductBacklogService
{
    private readonly IProductBacklog _backlogs;

    public ProductBacklogService(IProductBacklog backlogs)
    {
        _backlogs = backlogs;
    }

    public Backlog GetBacklog(Guid productId) => _backlogs.Get(productId);

    public BacklogReceipt? FindReceipt(Guid productId, Guid operationId) => _backlogs.FindReceipt(productId, operationId);

    public BacklogReceipt Execute(BacklogOperation operation)
    {
        if (operation.ProductId == Guid.Empty || operation.OperationId == Guid.Empty ||
            operation.ExpectedRevision is < 0 or int.MaxValue || string.IsNullOrWhiteSpace(operation.Actor))
            throw new ArgumentException("請提供有效產品、操作識別、操作者與預期修訂。");
        return _backlogs.Execute(operation, DateTimeOffset.UtcNow);
    }
}
