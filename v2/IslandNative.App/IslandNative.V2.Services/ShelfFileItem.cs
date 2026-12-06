using System;

namespace IslandNative.V2.Services;

public sealed record ShelfFileItem(string FullPath, string FileName, string Extension, string SizeText, DateTime AddedAt);
