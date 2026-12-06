namespace IslandNative.V2.Services;

public sealed record TrayIconEntry(string Name, string Tooltip, string ExePath, nint WindowHandle, byte[]? IconPngBytes);
