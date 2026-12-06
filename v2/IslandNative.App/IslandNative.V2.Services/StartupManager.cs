using System;
using System.IO;
using IslandNative.V2.Core;
using Microsoft.Win32;

namespace IslandNative.V2.Services;

public static class StartupManager
{
	public const string RunKeyPath = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

	public const string DefaultValueName = "IslandNative";

	public static string GetPreferredExePath()
	{
		string text = Path.Combine(AppSettings.DataDir, "v2", "IslandNative.exe");
		if (File.Exists(text))
		{
			return text;
		}
		string processPath = Environment.ProcessPath;
		if (!string.IsNullOrWhiteSpace(processPath) && processPath.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) && !Path.GetFileName(processPath).Equals("dotnet.exe", StringComparison.OrdinalIgnoreCase))
		{
			return processPath;
		}
		return text;
	}

	public static string BuildCommandLine(string exePath)
	{
		return "\"" + exePath + "\"";
	}

	public static bool IsEnabled(string valueName = "IslandNative")
	{
		try
		{
			using RegistryKey registryKey = Registry.CurrentUser.OpenSubKey("Software\\Microsoft\\Windows\\CurrentVersion\\Run", writable: false);
			return !string.IsNullOrWhiteSpace(registryKey?.GetValue(valueName) as string);
		}
		catch
		{
			return false;
		}
	}

	public static string? GetRegisteredCommand(string valueName = "IslandNative")
	{
		try
		{
			using RegistryKey registryKey = Registry.CurrentUser.OpenSubKey("Software\\Microsoft\\Windows\\CurrentVersion\\Run", writable: false);
			return registryKey?.GetValue(valueName) as string;
		}
		catch
		{
			return null;
		}
	}

	public static bool SetEnabled(bool enable, string? exePathOverride = null, string valueName = "IslandNative")
	{
		try
		{
			using RegistryKey registryKey = Registry.CurrentUser.OpenSubKey("Software\\Microsoft\\Windows\\CurrentVersion\\Run", writable: true) ?? Registry.CurrentUser.CreateSubKey("Software\\Microsoft\\Windows\\CurrentVersion\\Run", writable: true);
			if (registryKey == null)
			{
				return false;
			}
			if (enable)
			{
				string exePath = (string.IsNullOrWhiteSpace(exePathOverride) ? GetPreferredExePath() : exePathOverride);
				registryKey.SetValue(valueName, BuildCommandLine(exePath), RegistryValueKind.String);
			}
			else
			{
				registryKey.DeleteValue(valueName, throwOnMissingValue: false);
			}
			return true;
		}
		catch
		{
			return false;
		}
	}
}
