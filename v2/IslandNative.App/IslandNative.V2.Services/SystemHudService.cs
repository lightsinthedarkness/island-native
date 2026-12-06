using System;
using System.Runtime.InteropServices;
using NAudio.CoreAudioApi;

namespace IslandNative.V2.Services;

public sealed class SystemHudService : IDisposable
{
	private struct POINT_NATIVE
	{
		public int X;

		public int Y;
	}

	[StructLayout(LayoutKind.Sequential, CharSet = CharSet.Auto)]
	private struct PHYSICAL_MONITOR
	{
		public nint hPhysicalMonitor;

		[MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)]
		public string szPhysicalMonitorDescription;
	}

	private MMDeviceEnumerator? _enumerator;

	private MMDevice? _device;

	private bool _disposed;

	public int VolumePercent { get; private set; } = 50;

	public bool IsMuted { get; private set; }

	public int BrightnessPercent { get; private set; } = 80;

	public bool IsBrightnessSupported { get; private set; }

	public event Action<HudEvent>? HudChanged;

	public SystemHudService(bool startListeners = true)
	{
		if (startListeners)
		{
			TryInitAudio();
			TryReadBrightness();
		}
	}

	private void TryInitAudio()
	{
		try
		{
			_enumerator = new MMDeviceEnumerator();
			_device = _enumerator.GetDefaultAudioEndpoint(DataFlow.Render, Role.Multimedia);
			VolumePercent = (int)Math.Round(_device.AudioEndpointVolume.MasterVolumeLevelScalar * 100f);
			IsMuted = _device.AudioEndpointVolume.Mute;
			_device.AudioEndpointVolume.OnVolumeNotification += OnAudioVolumeNotification;
		}
		catch
		{
		}
	}

	private void OnAudioVolumeNotification(AudioVolumeNotificationData data)
	{
		if (!_disposed)
		{
			int num = Math.Clamp((int)Math.Round(data.MasterVolume * 100f), 0, 100);
			bool muted = data.Muted;
			if (num != VolumePercent || muted != IsMuted)
			{
				VolumePercent = num;
				IsMuted = muted;
				this.HudChanged?.Invoke(new HudEvent(HudKind.Volume, num, muted, muted ? "Mute" : $"Volume {num}%", DateTime.UtcNow));
			}
		}
	}

	public void SetVolumePercent(int pct)
	{
		int num = (VolumePercent = Math.Clamp(pct, 0, 100));
		try
		{
			if (_device != null)
			{
				if (IsMuted && num > 0)
				{
					_device.AudioEndpointVolume.Mute = false;
					IsMuted = false;
				}
				_device.AudioEndpointVolume.MasterVolumeLevelScalar = (float)num / 100f;
			}
		}
		catch
		{
		}
		this.HudChanged?.Invoke(new HudEvent(HudKind.Volume, num, IsMuted, IsMuted ? "Mute" : $"Volume {num}%", DateTime.UtcNow));
	}

	public void ToggleMute()
	{
		IsMuted = !IsMuted;
		try
		{
			if (_device != null)
			{
				_device.AudioEndpointVolume.Mute = IsMuted;
			}
		}
		catch
		{
		}
		this.HudChanged?.Invoke(new HudEvent(HudKind.Volume, VolumePercent, IsMuted, IsMuted ? "Mute" : $"Volume {VolumePercent}%", DateTime.UtcNow));
	}

	public bool SetBrightnessPercent(int pct)
	{
		int num = (BrightnessPercent = Math.Clamp(pct, 0, 100));
		bool num3 = TryWriteBrightness(num);
		if (num3)
		{
			IsBrightnessSupported = true;
		}
		Action<HudEvent>? action = this.HudChanged;
		if (action != null)
		{
			action(new HudEvent(HudKind.Brightness, num, IsMuted: false, $"Kecerahan {num}%", DateTime.UtcNow));
			return num3;
		}
		return num3;
	}

	private void TryReadBrightness()
	{
		try
		{
			nint num = MonitorFromPoint(new POINT_NATIVE
			{
				X = 1,
				Y = 1
			}, 1u);
			if (num == IntPtr.Zero || !GetNumberOfPhysicalMonitorsFromHMONITOR(num, out var pdwNumberOfPhysicalMonitors) || pdwNumberOfPhysicalMonitors == 0)
			{
				return;
			}
			PHYSICAL_MONITOR[] array = new PHYSICAL_MONITOR[pdwNumberOfPhysicalMonitors];
			if (!GetPhysicalMonitorsFromHMONITOR(num, pdwNumberOfPhysicalMonitors, array))
			{
				return;
			}
			try
			{
				if (GetMonitorBrightness(array[0].hPhysicalMonitor, out var pdwMinimumBrightness, out var pdwCurrentBrightness, out var pdwMaximumBrightness) && pdwMaximumBrightness > pdwMinimumBrightness)
				{
					BrightnessPercent = Math.Clamp((int)Math.Round((double)(pdwCurrentBrightness - pdwMinimumBrightness) * 100.0 / (double)(pdwMaximumBrightness - pdwMinimumBrightness)), 0, 100);
					IsBrightnessSupported = true;
				}
			}
			finally
			{
				DestroyPhysicalMonitors(pdwNumberOfPhysicalMonitors, array);
			}
		}
		catch
		{
			IsBrightnessSupported = false;
		}
	}

	private static bool TryWriteBrightness(int pct)
	{
		try
		{
			nint num = MonitorFromPoint(new POINT_NATIVE
			{
				X = 1,
				Y = 1
			}, 1u);
			if (num == IntPtr.Zero)
			{
				return false;
			}
			if (!GetNumberOfPhysicalMonitorsFromHMONITOR(num, out var pdwNumberOfPhysicalMonitors) || pdwNumberOfPhysicalMonitors == 0)
			{
				return false;
			}
			PHYSICAL_MONITOR[] array = new PHYSICAL_MONITOR[pdwNumberOfPhysicalMonitors];
			if (!GetPhysicalMonitorsFromHMONITOR(num, pdwNumberOfPhysicalMonitors, array))
			{
				return false;
			}
			try
			{
				if (!GetMonitorBrightness(array[0].hPhysicalMonitor, out var pdwMinimumBrightness, out var _, out var pdwMaximumBrightness) || pdwMaximumBrightness <= pdwMinimumBrightness)
				{
					return false;
				}
				uint dwNewBrightness = pdwMinimumBrightness + (uint)Math.Round((double)(pdwMaximumBrightness - pdwMinimumBrightness) * ((double)pct / 100.0));
				return SetMonitorBrightness(array[0].hPhysicalMonitor, dwNewBrightness);
			}
			finally
			{
				DestroyPhysicalMonitors(pdwNumberOfPhysicalMonitors, array);
			}
		}
		catch
		{
			return false;
		}
	}

	public void Dispose()
	{
		_disposed = true;
		try
		{
			if (_device != null)
			{
				_device.AudioEndpointVolume.OnVolumeNotification -= OnAudioVolumeNotification;
				_device.Dispose();
				_device = null;
			}
			_enumerator?.Dispose();
			_enumerator = null;
		}
		catch
		{
		}
	}

	[DllImport("user32.dll")]
	private static extern nint MonitorFromPoint(POINT_NATIVE pt, uint dwFlags);

	[DllImport("dxva2.dll", SetLastError = true)]
	private static extern bool GetNumberOfPhysicalMonitorsFromHMONITOR(nint hMonitor, out uint pdwNumberOfPhysicalMonitors);

	[DllImport("dxva2.dll", SetLastError = true)]
	private static extern bool GetPhysicalMonitorsFromHMONITOR(nint hMonitor, uint dwPhysicalMonitorArraySize, [Out] PHYSICAL_MONITOR[] pPhysicalMonitorArray);

	[DllImport("dxva2.dll", SetLastError = true)]
	private static extern bool DestroyPhysicalMonitors(uint dwPhysicalMonitorArraySize, [In] PHYSICAL_MONITOR[] pPhysicalMonitorArray);

	[DllImport("dxva2.dll", SetLastError = true)]
	private static extern bool GetMonitorBrightness(nint hMonitor, out uint pdwMinimumBrightness, out uint pdwCurrentBrightness, out uint pdwMaximumBrightness);

	[DllImport("dxva2.dll", SetLastError = true)]
	private static extern bool SetMonitorBrightness(nint hMonitor, uint dwNewBrightness);
}
