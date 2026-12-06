using System;

namespace IslandNative.V2.Services;

public sealed record AgentActivityState(bool IsActive, string AgentName, string Summary, DateTime StartedAt);
