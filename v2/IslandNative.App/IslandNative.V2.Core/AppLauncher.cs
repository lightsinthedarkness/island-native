using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Xml.Linq;

namespace IslandNative.V2.Core;

public static class AppLauncher
{
	private static readonly Dictionary<string, string?> AumidCache = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);

	public static bool IsPackagedPath(string? exePath)
	{
		if (!string.IsNullOrWhiteSpace(exePath))
		{
			return exePath.Contains("\\WindowsApps\\", StringComparison.OrdinalIgnoreCase);
		}
		return false;
	}

	public static string? ParsePackageFamilyName(string packageDirName)
	{
		if (string.IsNullOrWhiteSpace(packageDirName))
		{
			return null;
		}
		int num = packageDirName.IndexOf("__", StringComparison.Ordinal);
		if (num <= 0 || num + 2 >= packageDirName.Length)
		{
			return null;
		}
		int num2 = num + 2;
		string text = packageDirName.Substring(num2, packageDirName.Length - num2);
		int num3 = packageDirName.IndexOf('_');
		if (num3 <= 0 || num3 >= num)
		{
			return null;
		}
		return packageDirName.Substring(0, num3) + "_" + text;
	}

	public static string? ResolveAumid(string exePath)
	{
		if (AumidCache.TryGetValue(exePath, out string value))
		{
			return value;
		}
		try
		{
			string directoryName = Path.GetDirectoryName(exePath);
			if (string.IsNullOrEmpty(directoryName))
			{
				return null;
			}
			string text = ParsePackageFamilyName(new DirectoryInfo(directoryName).Name);
			if (text == null)
			{
				return null;
			}
			string text2 = Path.Combine(directoryName, "AppxManifest.xml");
			string text3 = "App";
			if (File.Exists(text2))
			{
				XDocument xDocument = XDocument.Load(text2);
				string exeName = Path.GetFileName(exePath);
				List<XElement> source = (from e in xDocument.Descendants()
					where e.Name.LocalName == "Application"
					select e).ToList();
				string text4 = (source.FirstOrDefault((XElement a) => string.Equals(Path.GetFileName(a.Attribute("Executable")?.Value), exeName, StringComparison.OrdinalIgnoreCase)) ?? source.FirstOrDefault())?.Attribute("Id")?.Value;
				if (!string.IsNullOrWhiteSpace(text4))
				{
					text3 = text4;
				}
			}
			string text5 = text + "!" + text3;
			AumidCache[exePath] = text5;
			return text5;
		}
		catch
		{
			AumidCache[exePath] = null;
			return null;
		}
	}

	public static bool Launch(string exePath)
	{
		if (string.IsNullOrWhiteSpace(exePath))
		{
			return false;
		}
		try
		{
			if (IsPackagedPath(exePath))
			{
				string text = ResolveAumid(exePath);
				if (!string.IsNullOrEmpty(text))
				{
					Process.Start(new ProcessStartInfo("shell:AppsFolder\\" + text)
					{
						UseShellExecute = true
					});
					return true;
				}
			}
			Process.Start(new ProcessStartInfo(exePath)
			{
				UseShellExecute = true
			});
			return true;
		}
		catch
		{
			return false;
		}
	}
}
