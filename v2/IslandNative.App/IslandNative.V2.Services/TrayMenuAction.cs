using System;

namespace IslandNative.V2.Services;

public sealed record TrayMenuAction(string Label, Action Execute, bool IsSeparatorAfter = false);
