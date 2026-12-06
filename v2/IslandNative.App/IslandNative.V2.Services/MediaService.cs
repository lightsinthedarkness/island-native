using System;
using System.IO;
using System.Threading.Tasks;
using Windows.Media.Control;
using Windows.Storage.Streams;

namespace IslandNative.V2.Services;

public sealed class MediaService : IDisposable
{
	private GlobalSystemMediaTransportControlsSessionManager? _manager;

	private GlobalSystemMediaTransportControlsSession? _currentSession;

	private readonly object _lock = new object();

	private bool _disposed;

	public MediaSnapshot Current { get; private set; } = new MediaSnapshot(IsActive: false, IsPlaying: false, "", "", "", TimeSpan.Zero, TimeSpan.Zero, null);

	public event Action<MediaSnapshot>? MediaChanged;

	public async Task StartAsync()
	{
		_ = 1;
		try
		{
			_manager = await GlobalSystemMediaTransportControlsSessionManager.RequestAsync();
			if (!(_manager == null))
			{
				_manager.CurrentSessionChanged += delegate
				{
					RefreshSessionAsync();
				};
				await RefreshSessionAsync();
			}
		}
		catch
		{
		}
	}

	public async Task RefreshSessionAsync()
	{
		if (_disposed || _manager == null)
		{
			return;
		}
		try
		{
			GlobalSystemMediaTransportControlsSession session = _manager.GetCurrentSession();
			lock (_lock)
			{
				if (_currentSession != session)
				{
					if (_currentSession != null)
					{
						_currentSession.MediaPropertiesChanged -= OnSessionChanged;
						_currentSession.PlaybackInfoChanged -= OnSessionChanged;
						_currentSession.TimelinePropertiesChanged -= OnSessionChanged;
					}
					_currentSession = session;
					if (_currentSession != null)
					{
						_currentSession.MediaPropertiesChanged += OnSessionChanged;
						_currentSession.PlaybackInfoChanged += OnSessionChanged;
						_currentSession.TimelinePropertiesChanged += OnSessionChanged;
					}
				}
			}
			if (session == null)
			{
				Publish(new MediaSnapshot(IsActive: false, IsPlaying: false, "", "", "", TimeSpan.Zero, TimeSpan.Zero, null));
				return;
			}
			GlobalSystemMediaTransportControlsSessionMediaProperties props = await session.TryGetMediaPropertiesAsync();
			GlobalSystemMediaTransportControlsSessionPlaybackInfo playbackInfo = session.GetPlaybackInfo();
			GlobalSystemMediaTransportControlsSessionTimelineProperties timeline = session.GetTimelineProperties();
			bool isPlaying = playbackInfo.PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Playing;
			bool isActive = isPlaying || playbackInfo.PlaybackStatus == GlobalSystemMediaTransportControlsSessionPlaybackStatus.Paused;
			byte[] thumbBytes = null;
			if (props?.Thumbnail != null)
			{
				try
				{
					using IRandomAccessStreamWithContentType stream = await props.Thumbnail.OpenReadAsync();
					using Stream netStream = stream.AsStreamForRead();
					using MemoryStream ms = new MemoryStream();
					await netStream.CopyToAsync(ms);
					thumbBytes = ms.ToArray();
				}
				catch
				{
				}
			}
			string sourceApp = FriendlySource(session.SourceAppUserModelId ?? "");
			DateTimeOffset value = ((timeline.LastUpdatedTime.Year >= 2000) ? timeline.LastUpdatedTime.ToUniversalTime() : DateTimeOffset.UtcNow);
			Publish(new MediaSnapshot(isActive && !string.IsNullOrWhiteSpace(props?.Title), isPlaying, props?.Title ?? "", props?.Artist ?? "", sourceApp, timeline.Position, (timeline.EndTime > timeline.StartTime) ? (timeline.EndTime - timeline.StartTime) : TimeSpan.Zero, thumbBytes, value));
		}
		catch
		{
		}
	}

	public async Task TogglePlayPauseAsync()
	{
		try
		{
			if (_currentSession != null)
			{
				await _currentSession.TryTogglePlayPauseAsync();
			}
		}
		catch
		{
		}
	}

	public async Task NextAsync()
	{
		try
		{
			if (_currentSession != null)
			{
				await _currentSession.TrySkipNextAsync();
			}
		}
		catch
		{
		}
	}

	public async Task PreviousAsync()
	{
		try
		{
			if (_currentSession != null)
			{
				await _currentSession.TrySkipPreviousAsync();
			}
		}
		catch
		{
		}
	}

	public static TimeSpan ComputeSeekPosition(float clickX, float barLeft, float barWidth, TimeSpan duration)
	{
		if (barWidth <= 1f || duration <= TimeSpan.Zero)
		{
			return TimeSpan.Zero;
		}
		double num = Math.Clamp((clickX - barLeft) / barWidth, 0.0, 1.0);
		return TimeSpan.FromTicks((long)((double)duration.Ticks * num));
	}

	public async Task SeekAsync(TimeSpan target)
	{
		MediaSnapshot current = Current;
		if (current.Duration <= TimeSpan.Zero)
		{
			return;
		}
		TimeSpan position = ((target < TimeSpan.Zero) ? TimeSpan.Zero : ((target > current.Duration) ? current.Duration : target));
		Publish(current with
		{
			Position = position,
			TimelineUpdatedUtc = DateTimeOffset.UtcNow
		});
		try
		{
			if (_currentSession != null)
			{
				await _currentSession.TryChangePlaybackPositionAsync(position.Ticks);
			}
		}
		catch
		{
		}
	}

	private void OnSessionChanged(GlobalSystemMediaTransportControlsSession sender, object args)
	{
		RefreshSessionAsync();
	}

	private void Publish(MediaSnapshot snap)
	{
		Current = snap;
		this.MediaChanged?.Invoke(snap);
	}

	internal void SetSnapshotForTest(MediaSnapshot snap)
	{
		Publish(snap);
	}

	private static string FriendlySource(string aumid)
	{
		if (string.IsNullOrWhiteSpace(aumid))
		{
			return "Media";
		}
		string text = aumid.ToLowerInvariant();
		if (text.Contains("spotify"))
		{
			return "Spotify";
		}
		if (text.Contains("brave"))
		{
			return "Brave";
		}
		if (text.Contains("chrome"))
		{
			return "Chrome";
		}
		if (text.Contains("msedge"))
		{
			return "Edge";
		}
		if (text.Contains("firefox"))
		{
			return "Firefox";
		}
		if (text.Contains("vlc"))
		{
			return "VLC";
		}
		if (text.Contains("applemusic"))
		{
			return "Apple Music";
		}
		int num = aumid.IndexOf('!');
		string text2 = ((num > 0) ? aumid.Substring(0, num) : aumid);
		int num2 = text2.LastIndexOf('.');
		if (num2 < 0 || num2 + 1 >= text2.Length)
		{
			return text2;
		}
		string text3 = text2;
		int num3 = num2 + 1;
		return text3.Substring(num3, text3.Length - num3);
	}

	public void Dispose()
	{
		_disposed = true;
		lock (_lock)
		{
			if (_currentSession != null)
			{
				_currentSession.MediaPropertiesChanged -= OnSessionChanged;
				_currentSession.PlaybackInfoChanged -= OnSessionChanged;
				_currentSession.TimelinePropertiesChanged -= OnSessionChanged;
				_currentSession = null;
			}
		}
	}
}
