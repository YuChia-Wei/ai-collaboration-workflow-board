using System.Text;
using ArchPrecept.Contracts.Domain;

namespace ProductRegistry.Domains;

public sealed class Product : IAggregateRoot<Guid>
{
    private Product(Guid id, string name, int revision)
    {
        if (id == Guid.Empty || revision < 1)
            throw new ArgumentException("產品需要有效的識別碼與登錄修訂。");
        Id = id;
        Name = ValidateName(name);
        Revision = revision;
    }

    public Guid Id { get; }
    public string Name { get; }
    public int Revision { get; }
    int IAggregateRoot<Guid>.Version => Revision;

    public static string ValidateName(string? name)
    {
        var trimmed = name?.Trim();
        if (string.IsNullOrEmpty(trimmed) || ExceedsNameLimit(trimmed))
            throw new ArgumentException("產品名稱須為 1 至 160 個字元。");
        return trimmed;
    }

    private static bool ExceedsNameLimit(string name)
    {
        const int limit = 160;
        if (name.Length <= limit) return false;

        var count = 0;
        foreach (var _ in name.EnumerateRunes())
            if (++count > limit) return true;
        return false;
    }

    public static Product Create(Guid id, string name) => new(id, name, 1);
    public static Product Restore(Guid id, string name, int revision) => new(id, name, revision);
    public Product Rename(string name) => new(Id, name, checked(Revision + 1));
}
