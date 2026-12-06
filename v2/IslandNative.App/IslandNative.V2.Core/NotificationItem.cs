using System;

namespace IslandNative.V2.Core;

public sealed record NotificationItem(string Id, string AppName, string Sender, string Message, DateTime Timestamp, bool IsChat, string AccentHex = "#60A5FA", long ChatId = 0L);
