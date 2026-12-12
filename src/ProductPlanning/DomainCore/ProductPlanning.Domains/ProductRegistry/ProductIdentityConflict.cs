namespace ProductRegistry.Domains;

public sealed class ProductIdentityConflict(string message) : Exception(message);
