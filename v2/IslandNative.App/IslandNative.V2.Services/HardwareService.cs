using System;
using System.Net.NetworkInformation;
using System.Threading;
using System.Windows.Forms;
using LibreHardwareMonitor.Hardware;

namespace IslandNative.V2.Services;

public sealed class HardwareService : IDisposable
{
	private readonly Computer _computer;

	private readonly System.Threading.Timer _timer;

	private bool _opened;

	private bool _disposed;

	public HardwareSnapshot Current { get; private set; } = new HardwareSnapshot(0f, 0f, 0f, 0f, 0f, 0f, 100, IsCharging: false, WifiOnline: true, DateTime.Now.ToString("HH:mm"));

	public event Action<HardwareSnapshot>? Updated;

	public HardwareService()
	{
		_computer = new Computer
		{
			IsCpuEnabled = true,
			IsGpuEnabled = true,
			IsMemoryEnabled = true
		};
		_timer = new System.Threading.Timer(delegate
		{
			Poll();
		}, null, TimeSpan.FromMilliseconds(400L, 0L), TimeSpan.FromSeconds(2L));
	}

	private void Poll()
	{
		if (_disposed)
		{
			return;
		}
		try
		{
			if (!_opened)
			{
				_computer.Open();
				_opened = true;
			}
			float cpuLoad = 0f;
			float num = 0f;
			float num2 = 0f;
			float num3 = 0f;
			float num4 = 0f;
			float num5 = 0f;
			foreach (IHardware item in _computer.Hardware)
			{
				item.Update();
				ISensor[] sensors = item.Sensors;
				foreach (ISensor sensor in sensors)
				{
					if (!sensor.Value.HasValue)
					{
						continue;
					}
					float value = sensor.Value.Value;
					if (item.HardwareType == HardwareType.Cpu)
					{
						if (sensor.SensorType == SensorType.Load && sensor.Name.Contains("Total", StringComparison.OrdinalIgnoreCase))
						{
							cpuLoad = value;
						}
						else if (sensor.SensorType == SensorType.Temperature && (num == 0f || sensor.Name.Contains("Package", StringComparison.OrdinalIgnoreCase)))
						{
							num = value;
						}
						continue;
					}
					HardwareType hardwareType = item.HardwareType;
					if ((uint)(hardwareType - 4) <= 2u)
					{
						if (sensor.SensorType == SensorType.Load && (num2 == 0f || sensor.Name.Contains("Core", StringComparison.OrdinalIgnoreCase)))
						{
							num2 = value;
						}
						else if (sensor.SensorType == SensorType.Temperature && (num3 == 0f || sensor.Name.Contains("Core", StringComparison.OrdinalIgnoreCase)))
						{
							num3 = value;
						}
					}
					else if (item.HardwareType == HardwareType.Memory)
					{
						if (sensor.SensorType == SensorType.Data && sensor.Name.Equals("Memory Used", StringComparison.OrdinalIgnoreCase))
						{
							num4 = value;
						}
						else if (sensor.SensorType == SensorType.Data && sensor.Name.Equals("Memory Available", StringComparison.OrdinalIgnoreCase))
						{
							num5 = value;
						}
					}
				}
			}
			PowerStatus powerStatus = System.Windows.Forms.SystemInformation.PowerStatus;
			int batteryPercent = ((powerStatus.BatteryLifePercent <= 1f) ? ((int)Math.Round(powerStatus.BatteryLifePercent * 100f)) : 100);
			bool isCharging = powerStatus.PowerLineStatus == PowerLineStatus.Online;
			bool isNetworkAvailable = NetworkInterface.GetIsNetworkAvailable();
			HardwareSnapshot obj = (Current = new HardwareSnapshot(cpuLoad, num, num2, num3, num4, num4 + num5, batteryPercent, isCharging, isNetworkAvailable, DateTime.Now.ToString("HH:mm")));
			this.Updated?.Invoke(obj);
		}
		catch
		{
		}
	}

	public void Dispose()
	{
		_disposed = true;
		_timer.Dispose();
		try
		{
			if (_opened)
			{
				_computer.Close();
			}
		}
		catch
		{
		}
	}
}
