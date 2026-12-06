namespace IslandNative.V2.Services;

public sealed record DockAppItem(string DisplayName, string ExePath, nint Hwnd, bool IsRunning, bool IsPinned, bool IsForeground);
