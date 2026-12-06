using System;

namespace IslandNative.V2.Services;

public sealed record WeatherSnapshot(bool Available, double TempC, string Condition, string City, DateTime FetchedAtUtc);
