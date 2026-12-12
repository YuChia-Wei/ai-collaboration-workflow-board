using ProductRegistry.Domains;

namespace ProductRegistry.Applications;

public sealed class ProductRegistryService
{
    private readonly IProductRegistry _registry;

    public ProductRegistryService(IProductRegistry registry)
    {
        _registry = registry;
    }

    public ProductPage List(int limit, Guid? cursor)
    {
        if (limit is < 1 or > 100)
            throw new ArgumentException("每頁筆數須介於 1 與 100。");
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
        return _registry.Change(command, current => Decide(command, current));
    }

    private static RegistrationReceipt Decide(ProductChange command, Product? current)
    {
        var revision = current?.Revision ?? 0;
        var error = command.Action switch
        {
            RegistrationAction.Create when current is not null => "product_already_exists",
            RegistrationAction.Rename when current is null => "product_not_found",
            _ when command.ExpectedRevision != revision => "revision_conflict",
            _ => null
        };
        if (error is not null)
            return new RegistrationReceipt(command.ProductId, command.OperationId, false, revision, null, error);
        var product = current is null ? Product.Create(command.ProductId, command.Name) : current.Rename(command.Name);
        return new RegistrationReceipt(product.Id, command.OperationId, true, product.Revision, ProductSummary.From(product), null);
    }
}
