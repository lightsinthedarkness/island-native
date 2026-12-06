namespace IslandNative.V2.Services;

public sealed record CommandResult(string Title, string Subtitle, string Badge, CommandKind Kind, string Payload);
