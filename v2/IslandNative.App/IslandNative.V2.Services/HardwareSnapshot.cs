namespace IslandNative.V2.Services;

public sealed record HardwareSnapshot(float CpuLoad, float CpuTemp, float GpuLoad, float GpuTemp, float RamUsedGb, float RamTotalGb, int BatteryPercent, bool IsCharging, bool WifiOnline, string ClockText);
