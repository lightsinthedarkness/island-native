using System;
using System.Collections.Generic;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Win32;
using Windows.Devices.Enumeration;

namespace IslandNative.V2.Services;

public sealed class DeviceAlertService : IDisposable
{
	private const string AepIsConnected = "System.Devices.Aep.IsConnected";

	private const string BtAqsFilter = "(System.Devices.Aep.ProtocolId:=\"{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}\" OR System.Devices.Aep.ProtocolId:=\"{bb7bb05e-5972-42b5-94fc-76eaa7084d49}\")";

	private readonly object _lock = new object();

	private readonly Dictionary<string, (string Name, bool Connected)> _btDevices = new Dictionary<string, (string, bool)>(StringComparer.OrdinalIgnoreCase);

	private DeviceWatcher? _btWatcher;

	private System.Threading.Timer? _powerTimer;

	private bool _btBaselineReady;

	private bool _powerBaselineReady;

	private bool _lastCharging;

	private bool _lowBatteryNotified;

	private bool _fullBatteryNotified;

	private bool _disposed;

	public event Action<DeviceAlertEvent>? AlertRaised;

	public DeviceAlertService(bool startWatchers = true)
	{
		if (startWatchers)
		{
			StartPowerMonitor();
			StartBluetoothMonitor();
		}
	}

	private void StartPowerMonitor()
	{
		try
		{
			PowerStatus powerStatus = SystemInformation.PowerStatus;
			bool hasBattery = (powerStatus.BatteryChargeStatus & BatteryChargeStatus.NoSystemBattery) == 0;
			int batteryPercent = Math.Clamp((int)Math.Round(powerStatus.BatteryLifePercent * 100f), 0, 100);
			bool isCharging = powerStatus.PowerLineStatus == PowerLineStatus.Online;
			EvaluatePowerTransition(isCharging, batteryPercent, hasBattery, DateTime.UtcNow);
			SystemEvents.PowerModeChanged += OnPowerModeChanged;
			_powerTimer = new System.Threading.Timer(delegate
			{
				PollPower();
			}, null, 3000, 3500);
		}
		catch
		{
		}
	}

	private void OnPowerModeChanged(object sender, PowerModeChangedEventArgs e)
	{
		if (e.Mode == PowerModes.StatusChange)
		{
			PollPower();
		}
	}

	private void PollPower()
	{
		if (_disposed)
		{
			return;
		}
		try
		{
			PowerStatus powerStatus = SystemInformation.PowerStatus;
			bool hasBattery = (powerStatus.BatteryChargeStatus & BatteryChargeStatus.NoSystemBattery) == 0;
			int batteryPercent = Math.Clamp((int)Math.Round(powerStatus.BatteryLifePercent * 100f), 0, 100);
			bool isCharging = powerStatus.PowerLineStatus == PowerLineStatus.Online;
			DeviceAlertEvent deviceAlertEvent = EvaluatePowerTransition(isCharging, batteryPercent, hasBattery, DateTime.UtcNow);
			if (deviceAlertEvent != null)
			{
				this.AlertRaised?.Invoke(deviceAlertEvent);
			}
		}
		catch
		{
		}
	}

	public DeviceAlertEvent? EvaluatePowerTransition(bool isCharging, int batteryPercent, bool hasBattery, DateTime nowUtc)
	{
		lock (_lock)
		{
			int num = Math.Clamp(batteryPercent, 0, 100);
			if (!_powerBaselineReady)
			{
				_powerBaselineReady = true;
				_lastCharging = isCharging;
				_lowBatteryNotified = !isCharging && num <= 20;
				_fullBatteryNotified = isCharging && num >= 100;
				return null;
			}
			if (isCharging != _lastCharging)
			{
				_lastCharging = isCharging;
				if (isCharging)
				{
					_lowBatteryNotified = false;
					return new DeviceAlertEvent(DeviceAlertKind.ChargerConnected, "Mengisi Daya", hasBattery ? $"Baterai {num}% · Charger terpasang" : "Daya AC terhubung", hasBattery ? new int?(num) : ((int?)null), "#34D399", 3.2, nowUtc);
				}
				_fullBatteryNotified = false;
				return new DeviceAlertEvent(DeviceAlertKind.ChargerDisconnected, "Mode Baterai", hasBattery ? $"Sisa daya {num}% · Charger dicabut" : "Charger dicabut", hasBattery ? new int?(num) : ((int?)null), "#60A5FA", 3.0, nowUtc);
			}
			if (hasBattery)
			{
				if (!isCharging && num <= 20 && !_lowBatteryNotified)
				{
					_lowBatteryNotified = true;
					return new DeviceAlertEvent(DeviceAlertKind.BatteryLow, $"Baterai Lemah · {num}%", "Segera hubungkan charger Anda", num, "#F59E0B", 4.0, nowUtc);
				}
				if (num > 25)
				{
					_lowBatteryNotified = false;
				}
				if (isCharging && num >= 100 && !_fullBatteryNotified)
				{
					_fullBatteryNotified = true;
					return new DeviceAlertEvent(DeviceAlertKind.BatteryFull, "Baterai Penuh · 100%", "Charger sudah bisa dicabut", 100, "#34D399", 3.6, nowUtc);
				}
				if (num < 98)
				{
					_fullBatteryNotified = false;
				}
			}
			return null;
		}
	}

	private void StartBluetoothMonitor()
	{
		try
		{
			_btWatcher = DeviceInformation.CreateWatcher("(System.Devices.Aep.ProtocolId:=\"{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}\" OR System.Devices.Aep.ProtocolId:=\"{bb7bb05e-5972-42b5-94fc-76eaa7084d49}\")", new string[1] { "System.Devices.Aep.IsConnected" }, DeviceInformationKind.AssociationEndpoint);
			_btWatcher.Added += delegate(DeviceWatcher _, DeviceInformation info)
			{
				if (!_disposed)
				{
					bool flag = default(bool);
					int num;
					if (info.Properties.TryGetValue("System.Devices.Aep.IsConnected", out var value))
					{
						if (value is bool)
						{
							flag = (bool)value;
							num = 1;
						}
						else
						{
							num = 0;
						}
					}
					else
					{
						num = 0;
					}
					bool flag2 = (byte)((uint)num & (flag ? 1u : 0u)) != 0;
					string text = (string.IsNullOrWhiteSpace(info.Name) ? "Perangkat Bluetooth" : info.Name.Trim());
					bool flag3 = false;
					lock (_lock)
					{
						_btDevices[info.Id] = (text, flag2);
						flag3 = _btBaselineReady && flag2;
					}
					if (flag3)
					{
						RaiseBluetoothAlert(text, connected: true);
					}
				}
			};
			_btWatcher.Updated += delegate(DeviceWatcher _, DeviceInformationUpdate upd)
			{
				if (!_disposed && upd.Properties.TryGetValue("System.Devices.Aep.IsConnected", out var value) && value is bool flag)
				{
					string text = null;
					lock (_lock)
					{
						if (_btDevices.TryGetValue(upd.Id, out (string, bool) value2) && value2.Item2 != flag)
						{
							_btDevices[upd.Id] = (value2.Item1, flag);
							if (_btBaselineReady)
							{
								text = value2.Item1;
							}
						}
					}
					if (!string.IsNullOrEmpty(text))
					{
						RaiseBluetoothAlert(text, flag);
					}
				}
			};
			_btWatcher.EnumerationCompleted += delegate
			{
				lock (_lock)
				{
					_btBaselineReady = true;
				}
			};
			_btWatcher.Start();
		}
		catch
		{
		}
	}

	private void RaiseBluetoothAlert(string deviceName, bool connected)
	{
		this.AlertRaised?.Invoke(new DeviceAlertEvent((!connected) ? DeviceAlertKind.BluetoothDisconnected : DeviceAlertKind.BluetoothConnected, deviceName, connected ? "Bluetooth Terhubung" : "Bluetooth Terputus", null, connected ? "#38BDF8" : "#94A3B8", 3.4, DateTime.UtcNow));
	}

	public void SimulateAlert(DeviceAlertKind kind)
	{
		DateTime utcNow = DateTime.UtcNow;
		DeviceAlertEvent obj = kind switch
		{
			DeviceAlertKind.BluetoothConnected => new DeviceAlertEvent(kind, "AirPods Pro", "Bluetooth Terhubung", null, "#38BDF8", 3.4, utcNow), 
			DeviceAlertKind.BluetoothDisconnected => new DeviceAlertEvent(kind, "AirPods Pro", "Bluetooth Terputus", null, "#94A3B8", 3.2, utcNow), 
			DeviceAlertKind.ChargerConnected => new DeviceAlertEvent(kind, "Mengisi Daya", "Baterai 78% · Charger terpasang", 78, "#34D399", 3.2, utcNow), 
			DeviceAlertKind.BatteryLow => new DeviceAlertEvent(kind, "Baterai Lemah · 18%", "Segera hubungkan charger Anda", 18, "#F59E0B", 4.0, utcNow), 
			DeviceAlertKind.WellnessReminder => CreateWellnessReminder(utcNow), 
			_ => new DeviceAlertEvent(DeviceAlertKind.BatteryFull, "Baterai Penuh · 100%", "Charger sudah bisa dicabut", 100, "#34D399", 3.6, utcNow), 
		};
		this.AlertRaised?.Invoke(obj);
	}

	public static DeviceAlertEvent CreateWellnessReminder(DateTime nowUtc)
	{
		return new DeviceAlertEvent(DeviceAlertKind.WellnessReminder, "Waktunya Istirahat & Minum Air", "Alihkan pandangan 20 detik agar mata tetap segar", null, "#34D399", 10.0, nowUtc);
	}

	public void Dispose()
	{
		_disposed = true;
		try
		{
			SystemEvents.PowerModeChanged -= OnPowerModeChanged;
		}
		catch
		{
		}
		try
		{
			_powerTimer?.Dispose();
		}
		catch
		{
		}
		try
		{
			if (_btWatcher != null)
			{
				DeviceWatcherStatus status = _btWatcher.Status;
				if ((uint)(status - 1) <= 1u)
				{
					_btWatcher.Stop();
				}
				_btWatcher = null;
			}
		}
		catch
		{
		}
	}
}
