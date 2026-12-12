using ProductRegistry.Domains;
using Xunit;

namespace BoardPlanning.Tests.ProductRegistry;

public sealed class ProductDomainTests
{
    [Fact]
    public void Should_create_product_with_trimmed_name_and_revision_one_when_valid()
    {
        var productId = Guid.NewGuid();
        var rawName = "  門診預約  ";

        var product = WhenCreatingProduct(productId, rawName);

        ThenProductMatches(product, productId, "門診預約", expectedRevision: 1);
    }

    [Fact]
    public void Should_accept_exact_160_unicode_runes_including_surrogate_pairs_when_validating_name()
    {
        var emoji160 = string.Concat(Enumerable.Repeat("😀", 160));
        var padded = $"  {emoji160}  ";

        var product = WhenCreatingProduct(Guid.NewGuid(), padded);

        Assert.Equal(160, product.Name.EnumerateRunes().Count());
        Assert.Equal(320, product.Name.Length);
    }

    [Theory]
    [InlineData(null)]
    [InlineData("")]
    [InlineData("   \t\r\n  ")]
    public void Should_reject_null_empty_or_whitespace_name(string? invalidName)
    {
        var exception = Record.Exception(() => Product.ValidateName(invalidName));

        Assert.IsType<ArgumentException>(exception);
    }

    [Fact]
    public void Should_reject_161_unicode_runes_when_creating_or_renaming()
    {
        var overLimit = string.Concat(Enumerable.Repeat("漢", 161));
        var product = Product.Create(Guid.NewGuid(), "有效名稱");

        var createError = Record.Exception(() => Product.Create(Guid.NewGuid(), overLimit));
        var renameError = Record.Exception(() => product.Rename(overLimit));

        Assert.IsType<ArgumentException>(createError);
        Assert.IsType<ArgumentException>(renameError);
        Assert.Equal("有效名稱", product.Name);
        Assert.Equal(1, product.Revision);
    }

    [Fact]
    public void Should_reject_empty_guid_or_non_positive_revision_when_creating_or_restoring()
    {
        var emptyIdError = Record.Exception(() => Product.Create(Guid.Empty, "Valid"));
        var zeroRevisionError = Record.Exception(() => Product.Restore(Guid.NewGuid(), "Valid", 0));
        var negativeRevisionError = Record.Exception(() => Product.Restore(Guid.NewGuid(), "Valid", -1));

        Assert.IsType<ArgumentException>(emptyIdError);
        Assert.IsType<ArgumentException>(zeroRevisionError);
        Assert.IsType<ArgumentException>(negativeRevisionError);
    }

    [Fact]
    public void Should_increment_revision_and_preserve_identity_when_renaming()
    {
        var productId = Guid.NewGuid();
        var original = Product.Create(productId, "初版產品");

        var renamed = original.Rename(" 改名後產品 ");

        ThenProductMatches(renamed, productId, "改名後產品", expectedRevision: 2);
        ThenProductMatches(original, productId, "初版產品", expectedRevision: 1);
    }

    private static Product WhenCreatingProduct(Guid id, string name) => Product.Create(id, name);

    private static void ThenProductMatches(Product actual, Guid expectedId, string expectedName, int expectedRevision)
    {
        Assert.Equal(expectedId, actual.Id);
        Assert.Equal(expectedName, actual.Name);
        Assert.Equal(expectedRevision, actual.Revision);
    }
}
