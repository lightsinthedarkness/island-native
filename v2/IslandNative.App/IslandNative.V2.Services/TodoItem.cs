using System;

namespace IslandNative.V2.Services;

public sealed record TodoItem(string Id, string Text, bool Done, DateTime CreatedAt);
