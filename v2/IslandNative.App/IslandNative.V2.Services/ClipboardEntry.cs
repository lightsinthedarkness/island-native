using System;

namespace IslandNative.V2.Services;

public sealed record ClipboardEntry(string Text, DateTime CopiedAt, bool IsPinned = false);
