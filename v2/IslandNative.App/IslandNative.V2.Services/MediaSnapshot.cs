using System;

namespace IslandNative.V2.Services;

public sealed record MediaSnapshot(bool IsActive, bool IsPlaying, string Title, string Artist, string SourceApp, TimeSpan Position, TimeSpan Duration, byte[]? ThumbnailBytes, DateTimeOffset? TimelineUpdatedUtc = null)
{
	public TimeSpan GetLivePosition(DateTimeOffset? nowUtc = null)
	{
		TimeSpan timeSpan = ((Position < TimeSpan.Zero) ? TimeSpan.Zero : Position);
		if (IsPlaying && TimelineUpdatedUtc.HasValue)
		{
			TimeSpan timeSpan2 = (nowUtc ?? DateTimeOffset.UtcNow) - TimelineUpdatedUtc.Value;
			if (timeSpan2 > TimeSpan.Zero)
			{
				timeSpan += timeSpan2;
			}
		}
		if (Duration > TimeSpan.Zero && timeSpan > Duration)
		{
			timeSpan = Duration;
		}
		return timeSpan;
	}
}
