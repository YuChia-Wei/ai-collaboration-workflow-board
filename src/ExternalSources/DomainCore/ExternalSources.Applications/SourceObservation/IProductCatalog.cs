using SourceObservation.Domains;

namespace SourceObservation.Applications;

public sealed record CatalogReceipt(Guid ProductId, Guid OperationId, int Revision, bool Accepted, int Status, string? Error);
public interface IProductCatalog
{
    CatalogSnapshot Read(Guid product);
    CatalogReceipt Replace(Guid product, Guid operation, int expectedRevision, CatalogObservation observation, string actor);
    CatalogReceipt? Find(Guid product, Guid operation);
}
