using ProductRegistry.Domains;

namespace ProductRegistry.Applications;

public enum RegistrationAction { Create, Rename }

public sealed record ProductChange(Guid ProductId, Guid OperationId, int ExpectedRevision, string Name, RegistrationAction Action);
public sealed record ProductSummary(Guid Id, string Name, int Revision)
{
    public static ProductSummary From(Product product) => new(product.Id, product.Name, product.Revision);
}

public sealed record ProductPage(IReadOnlyList<ProductSummary> Items, Guid? NextCursor);
public sealed record RegistrationReceipt(Guid ProductId, Guid OperationId, bool Accepted, int Revision, ProductSummary? Product, string? Error);

public interface IProductRegistry : ProductPlanning.Applications.IPlanningRepository
{
    ProductPage List(int limit, Guid? cursor);
    Product? Get(Guid id);
    RegistrationReceipt? FindReceipt(Guid productId, Guid operationId);
    RegistrationReceipt Change(ProductChange command, Func<Product?, RegistrationReceipt> decide);
}
