using ProductRegistry.Domains;

namespace ProductRegistry.Applications;

public sealed class ProductRegistryService
{
    public const int MaximumPageSize = 100;
    private readonly IProductRegistry _registry;

    public ProductRegistryService(IProductRegistry registry)
    {
        _registry = registry;
    }

    public ProductPage List(int limit, Guid? cursor)
    {
        if (limit is < 1 or > MaximumPageSize)
            throw new ArgumentException($"每頁筆數須介於 1 與 {MaximumPageSize}。");
        return _registry.List(limit, cursor);
    }

    public ProductSummary Get(Guid id) =>
        ProductSummary.From(_registry.Get(id) ?? throw new KeyNotFoundException("找不到產品。"));

    public RegistrationReceipt? FindReceipt(Guid productId, Guid operationId) =>
        _registry.FindReceipt(productId, operationId);

    public RegistrationReceipt Change(ProductChange command)
    {
        if (command.ProductId == Guid.Empty || command.OperationId == Guid.Empty || command.ExpectedRevision < 0)
            throw new ArgumentException("請提供產品識別碼、操作識別碼及有效的預期修訂。");
        Product.ValidateName(command.Name);
        return _registry.Change(command, current =>
        {
            var decision = Decide(command.ProductId, command.Action, command.ExpectedRevision, command.Name, current);
            return new RegistrationReceipt(command.ProductId, command.OperationId, decision.Error is null,
                decision.Product?.Revision ?? current?.Revision ?? 0, decision.Product, decision.Error);
        });
    }

    // The two entry points have distinct operation identities and share this decision.
    public static (ProductSummary? Product, string? Error) Decide(Guid productId, RegistrationAction action,
        long expectedRevision, string name, Product? current)
    {
        var revision = current?.Revision ?? 0;
        var error = action switch
        {
            RegistrationAction.Create when current is not null => "product_already_exists",
            RegistrationAction.Rename when current is null => "product_not_found",
            _ when expectedRevision != revision => "revision_conflict",
            _ => null
        };
        if (error is not null)
            return (null, error);
        var product = current is null ? Product.Create(productId, name) : current.Rename(name);
        return (ProductSummary.From(product), null);
    }
}
