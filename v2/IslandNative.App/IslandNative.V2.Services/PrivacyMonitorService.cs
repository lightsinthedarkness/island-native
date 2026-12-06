using System;
using System.Collections.Generic;
using System.IO;
using System.Threading;
using Microsoft.Win32;
using NAudio.CoreAudioApi;

namespace IslandNative.V2.Services;

public sealed class PrivacyMonitorService : IDisposable
{
	private const string ConsentBase = "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore";

	private readonly Timer? _pollTimer;

	private MMDeviceEnumerator? _enumerator;

	private MMDevice? _captureDevice;

	private bool _disposed;

	public bool IsMicActive { get; private set; }

	public string MicAppName { get; private set; } = "";

	public bool IsCamActive { get; private set; }

	public string CamAppName { get; private set; } = "";

	public bool IsMicMuted { get; private set; }

	public event Action? Changed;

	public PrivacyMonitorService(bool startPolling = true)
	{
		if (startPolling)
		{
			TryInitCaptureAudio();
			PollOnce();
			_pollTimer = new Timer(delegate
			{
				PollOnce();
			}, null, 2200, 2500);
		}
	}

	private void TryInitCaptureAudio()
	{
		try
		{
			_enumerator = new MMDeviceEnumerator();
			_captureDevice = _enumerator.GetDefaultAudioEndpoint(DataFlow.Capture, Role.Communications);
			IsMicMuted = _captureDevice.AudioEndpointVolume.Mute;
		}
		catch
		{
		}
	}

	public bool ToggleMicMute()
	{
		IsMicMuted = !IsMicMuted;
		try
		{
			if (_captureDevice != null)
			{
				_captureDevice.AudioEndpointVolume.Mute = IsMicMuted;
			}
		}
		catch
		{
		}
		this.Changed?.Invoke();
		return IsMicMuted;
	}

	public void SetStateForTest(bool micActive, string micApp, bool camActive, string camApp, bool micMuted = false)
	{
		IsMicActive = micActive;
		MicAppName = micApp;
		IsCamActive = camActive;
		CamAppName = camApp;
		IsMicMuted = micMuted;
	}

	private void PollOnce()
	{
		if (_disposed)
		{
			return;
		}
		try
		{
			(bool Active, string AppName) tuple = ReadConsentCategory("microphone");
			bool item = tuple.Active;
			string item2 = tuple.AppName;
			(bool Active, string AppName) tuple2 = ReadConsentCategory("webcam");
			bool item3 = tuple2.Active;
			string item4 = tuple2.AppName;
			bool flag = IsMicMuted;
			try
			{
				if (_captureDevice != null)
				{
					flag = _captureDevice.AudioEndpointVolume.Mute;
				}
			}
			catch
			{
			}
			if (item != IsMicActive || item2 != MicAppName || item3 != IsCamActive || item4 != CamAppName || flag != IsMicMuted)
			{
				IsMicActive = item;
				MicAppName = item2;
				IsCamActive = item3;
				CamAppName = item4;
				IsMicMuted = flag;
				this.Changed?.Invoke();
			}
		}
		catch
		{
		}
	}

	private static (bool Active, string AppName) ReadConsentCategory(string category)
	{
		List<ConsentUsageEntry> list = new List<ConsentUsageEntry>();
		try
		{
			using RegistryKey registryKey = Registry.CurrentUser.OpenSubKey("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\" + category);
			if (registryKey == null)
			{
				return (Active: false, AppName: "");
			}
			CollectEntries(registryKey, list);
			using RegistryKey registryKey2 = registryKey.OpenSubKey("NonPackaged");
			if (registryKey2 != null)
			{
				CollectEntries(registryKey2, list);
			}
		}
		catch
		{
		}
		return EvaluateActiveUsage(list);
	}

	private static void CollectEntries(RegistryKey parent, List<ConsentUsageEntry> list)
	{
		string[] subKeyNames = parent.GetSubKeyNames();
		foreach (string text in subKeyNames)
		{
			if (text.Equals("NonPackaged", StringComparison.OrdinalIgnoreCase))
			{
				continue;
			}
			try
			{
				using RegistryKey registryKey = parent.OpenSubKey(text);
				if (registryKey != null)
				{
					object value = registryKey.GetValue("LastUsedTimeStart");
					object value2 = registryKey.GetValue("LastUsedTimeStop");
					if (value is long num && num > 0 && value2 is long lastUsedStop)
					{
						list.Add(new ConsentUsageEntry(text, lastUsedStop));
					}
				}
			}
			catch
			{
			}
		}
	}

	public static (bool IsActive, string FriendlyApp) EvaluateActiveUsage(IEnumerable<ConsentUsageEntry> entries)
	{
		foreach (ConsentUsageEntry entry in entries)
		{
			if (entry.LastUsedStop == 0L && !string.IsNullOrWhiteSpace(entry.RawKeyName))
			{
				return (IsActive: true, FriendlyApp: CleanAppName(entry.RawKeyName));
			}
		}
		return (IsActive: false, FriendlyApp: "");
	}

	private static string CleanAppName(string raw)
	{
		string text = Path.GetFileNameWithoutExtension(raw.Replace('#', '\\'));
		if (!string.IsNullOrWhiteSpace(text))
		{
			int num = text.IndexOf('_');
			if (num > 0)
			{
				text = text.Substring(0, num);
			}
			int num2 = text.LastIndexOf('.');
			if (num2 >= 0 && num2 + 1 < text.Length)
			{
				string text2 = text;
				int num3 = num2 + 1;
				text = text2.Substring(num3, text2.Length - num3);
			}
			return text;
		}
		return raw;
	}

	public void Dispose()
	{
		_disposed = true;
		try
		{
			_pollTimer?.Dispose();
		}
		catch
		{
		}
		try
		{
			_captureDevice?.Dispose();
		}
		catch
		{
		}
		try
		{
			_enumerator?.Dispose();
		}
		catch
		{
		}
	}
}
