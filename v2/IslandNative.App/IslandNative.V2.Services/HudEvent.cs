using System;

namespace IslandNative.V2.Services;

public sealed record HudEvent(HudKind Kind, int Value, bool IsMuted, string Label, DateTime TimestampUtc);
