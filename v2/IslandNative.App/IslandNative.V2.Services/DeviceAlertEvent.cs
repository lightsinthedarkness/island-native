using System;

namespace IslandNative.V2.Services;

public sealed record DeviceAlertEvent(DeviceAlertKind Kind, string Title, string Subtitle, int? BatteryPercent, string AccentHex, double DurationSeconds, DateTime TimestampUtc);
