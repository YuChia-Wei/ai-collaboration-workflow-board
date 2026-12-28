using Delivery.Domains;

namespace Delivery.Applications;

public sealed record DeliveryOperation(Guid ProductId, Guid OperationId, int ExpectedRevision, string Actor, DeliveryChange Change);
public sealed record DeliveryReceipt(Guid ProductId, Guid OperationId, bool Accepted, int Revision, int Status, string? Error);

public interface IDelivery
{
    ProductDelivery Get(Guid productId);
    ItemDelivery GetItem(Guid productId, Guid itemId, string? recipient, string? environment);
    DeliveryReceipt Execute(DeliveryOperation operation);
    DeliveryReceipt? FindReceipt(Guid productId, Guid operationId);
}
