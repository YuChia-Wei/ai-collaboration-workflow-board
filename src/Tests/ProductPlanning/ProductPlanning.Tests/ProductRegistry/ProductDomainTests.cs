using ProductRegistry.Domains;
using Xunit;

namespace ProductPlanning.Tests.ProductRegistry;

public sealed class ProductDomainTests
{
    [Fact]
    public void Should_create_product_with_trimmed_name_and_revision_one_when_valid()
    {
        var proposal = GivenNewProduct("  門診預約  ");

        var product = WhenCreatingProduct(proposal);

        ThenProductMatches(product, proposal.Id, "門診預約", expectedRevision: 1);
    }

    [Fact]
    public void Should_accept_exact_160_unicode_runes_including_surrogate_pairs_when_validating_name()
    {
        var proposal = GivenNewProduct("  " + Repeat("😀", 160) + "  ");

        var product = WhenCreatingProduct(proposal);

        ThenEveryEmojiCountsAsOneCharacter(product, expectedCharacters: 160);
    }

    [Theory]
    [InlineData(null)]
    [InlineData("")]
    [InlineData("   \t\r\n  ")]
    public void Should_reject_null_empty_or_whitespace_name(string? invalidName)
    {
        var proposal = GivenNewProduct(invalidName);

        var error = WhenValidatingName(proposal.Name);

        ThenInputIsRejected(error);
    }

    [Fact]
    public void Should_reject_161_unicode_runes_when_creating_or_renaming()
    {
        var proposal = GivenNewProduct(Repeat("漢", 161));
        var existing = GivenRegisteredProduct("有效名稱");
        var productId = existing.Id;

        var createError = WhenAttemptingRegistration(proposal);
        var renameError = WhenAttemptingRename(existing, proposal.Name);

        ThenInputIsRejected(createError);
        ThenInputIsRejected(renameError);
        ThenProductMatches(existing, productId, "有效名稱", expectedRevision: 1);
    }

    [Fact]
    public void Should_reject_empty_guid_or_non_positive_revision_when_creating_or_restoring()
    {
        var proposal = GivenNewProduct("Valid", Guid.Empty);

        var createError = WhenAttemptingRegistration(proposal);
        var zeroRevision = WhenRestoringProduct(revision: 0);
        var negativeRevision = WhenRestoringProduct(revision: -1);

        ThenInputIsRejected(createError);
        ThenInputIsRejected(zeroRevision);
        ThenInputIsRejected(negativeRevision);
    }

    [Fact]
    public void Should_increment_revision_and_preserve_identity_when_renaming()
    {
        var original = GivenRegisteredProduct("初版產品");
        var productId = original.Id;

        var renamed = WhenRenamingProduct(original, " 改名後產品 ");

        ThenProductMatches(renamed, productId, "改名後產品", expectedRevision: 2);
        ThenProductMatches(original, productId, "初版產品", expectedRevision: 1);
    }

    private static (Guid Id, string? Name) GivenNewProduct(string? name, Guid? id = null) =>
        (id ?? Guid.NewGuid(), name);

    private static Product GivenRegisteredProduct(string name) => Product.Create(Guid.NewGuid(), name);

    private static string Repeat(string character, int count) => string.Concat(Enumerable.Repeat(character, count));

    private static Product WhenCreatingProduct((Guid Id, string? Name) proposal) =>
        Product.Create(proposal.Id, proposal.Name!);

    private static Product WhenRenamingProduct(Product product, string name) => product.Rename(name);

    private static Exception? WhenValidatingName(string? name) => Record.Exception(() => Product.ValidateName(name));

    private static Exception? WhenAttemptingRegistration((Guid Id, string? Name) proposal) =>
        Record.Exception(() => WhenCreatingProduct(proposal));

    private static Exception? WhenAttemptingRename(Product product, string? name) =>
        Record.Exception(() => WhenRenamingProduct(product, name!));

    private static Exception? WhenRestoringProduct(int revision) =>
        Record.Exception(() => Product.Restore(Guid.NewGuid(), "Valid", revision));

    private static void ThenInputIsRejected(Exception? error) => Assert.IsType<ArgumentException>(error);

    private static void ThenEveryEmojiCountsAsOneCharacter(Product product, int expectedCharacters)
    {
        Assert.Equal(expectedCharacters, product.Name.EnumerateRunes().Count());
        Assert.Equal(320, product.Name.Length);
    }

    private static void ThenProductMatches(Product actual, Guid expectedId, string expectedName, int expectedRevision)
    {
        Assert.Equal(expectedId, actual.Id);
        Assert.Equal(expectedName, actual.Name);
        Assert.Equal(expectedRevision, actual.Revision);
    }
}
