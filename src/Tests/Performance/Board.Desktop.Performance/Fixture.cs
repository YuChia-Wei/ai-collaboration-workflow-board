using ProductBacklog.Domains;
using ProductRegistry.Applications;
using WorkflowBoard.Desktop;

namespace Board.Desktop.Performance;

internal static class Fixture
{
    public const int Products = 12;
    public const int Cards = 8;

    public static Guid Id(int number) => new(number, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1);
    public static Guid Card(int product, int card) => Id(100 * product + card);
    public static string ProductName(int product) => $"診所 {product:D2}";
    public static string Title(int product, int card) => $"時段 {product:D2}-{card:D2}";

    public static async Task SeedAsync(DesktopWorkspace workspace)
    {
        for (var product = 1; product <= Products; product++)
        {
            var id = Id(product);
            var created = await workspace.ChangeProductAsync(new ProductChange(
                id, Id(2000 + product), 0, ProductName(product), RegistrationAction.Create));
            if (!created.Accepted || created.Product != new ProductSummary(id, ProductName(product), 1))
                throw new InvalidDataException($"Could not register product {product}.");

            for (var card = 1; card <= Cards; card++)
            {
                var result = await workspace.ExecuteAsync(id, Id(3000 + 100 * product + card), card - 1,
                    new CreateBacklogItem(Card(product, card), "Epic", Title(product, card)));
                if (!result.Accepted || result.Revision != card)
                    throw new InvalidDataException($"Could not seed card {product}/{card}.");
            }
        }
        CheckDirectory(await workspace.ListProductsAsync());
        for (var i = 1; i <= Products; i++)
            CheckSnapshot(i, await workspace.ReadAsync(Id(i)));
    }

    public static void CheckDirectory(IReadOnlyList<ProductSummary> directory)
    {
        if (directory.Count != Products ||
            directory.Where((row, i) => row != new ProductSummary(Id(i + 1), ProductName(i + 1), 1)).Any())
            throw new InvalidDataException("Unexpected product order, name or revision.");
    }

    public static void CheckSnapshot(int product, DesktopSnapshot snapshot)
    {
        if (snapshot.Product != new ProductSummary(Id(product), ProductName(product), 1) ||
            snapshot.Backlog.Revision != Cards || snapshot.Backlog.CalendarRevision != 0 ||
            snapshot.Backlog.Items.Count != Cards || snapshot.Backlog.Items.Where((item, i) =>
                item.Id != Card(product, i + 1) || item.Title != Title(product, i + 1)).Any())
            throw new InvalidDataException($"Unexpected snapshot for product {product}.");
    }
}
