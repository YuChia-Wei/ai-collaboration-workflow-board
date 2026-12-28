namespace ProductBacklog.Domains;

public sealed class BacklogConflict(string message) : Exception(message);
