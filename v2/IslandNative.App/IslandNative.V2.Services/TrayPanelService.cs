using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Threading;
using IslandNative.V2.Core;
using IslandNative.V2.Views;
using Microsoft.Win32;

namespace IslandNative.V2.Services;

public sealed class TrayPanelService
{
	private static readonly Dictionary<string, string> KnownFolderGuids = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase)
	{
		["{6D809377-6AF0-444B-8957-A3773F02200E}"] = Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),
		["{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}"] = Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86),
		["{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}"] = Environment.SystemDirectory,
		["{F38BF404-1D43-42F2-9305-67DE0B28FC23}"] = Environment.GetFolderPath(Environment.SpecialFolder.Windows),
		["{D65231B0-B2F1-4857-A4CE-A8E7C6EA7D27}"] = Environment.GetFolderPath(Environment.SpecialFolder.SystemX86)
	};

	private static readonly HashSet<string> IgnoredTrayExes = new HashSet<string>(StringComparer.OrdinalIgnoreCase) { "explorer.exe", "IslandNative.exe", "OfficeClickToRun.exe" };

	public IReadOnlyList<TrayIconEntry> Icons { get; private set; } = Array.Empty<TrayIconEntry>();

	public bool IsCapturing { get; private set; }

	public string StatusText { get; private set; } = "Siap memindai ikon tray";

	public event Action? Updated;

	public static bool IsValidTrayTileBounds(int width, int height)
	{
		if (width >= 10 && width <= 96 && height >= 10)
		{
			return height <= 96;
		}
		return false;
	}

	public static string ExpandKnownFolderPath(string rawPath)
	{
		if (string.IsNullOrWhiteSpace(rawPath))
		{
			return "";
		}
		string text = rawPath.Trim();
		if (text.StartsWith('{'))
		{
			int num = text.IndexOf('}');
			if (num > 0)
			{
				string key = text.Substring(0, num + 1);
				string text2 = text;
				int num2 = num + 1;
				string path = text2.Substring(num2, text2.Length - num2).TrimStart('\\');
				if (KnownFolderGuids.TryGetValue(key, out string value) && !string.IsNullOrEmpty(value))
				{
					return Path.Combine(value, path);
				}
			}
		}
		return text;
	}

	public void CaptureAsync()
	{
		if (IsCapturing)
		{
			return;
		}
		IsCapturing = true;
		StatusText = "Memindai ikon tray…";
		this.Updated?.Invoke();
		Task.Run(delegate
		{
			try
			{
				List<TrayIconEntry> list = (List<TrayIconEntry>)(Icons = CaptureRealTrayIcons());
				StatusText = ((list.Count > 0) ? $"{list.Count} ikon tray aktif · klik untuk buka aplikasi" : "Tidak ada ikon tray latar aktif");
			}
			catch (Exception ex)
			{
				StatusText = "Gagal memindai: " + ex.Message;
			}
			finally
			{
				IsCapturing = false;
				this.Updated?.Invoke();
			}
		});
	}

	public void ActivateEntry(TrayIconEntry entry)
	{
		if (entry == null)
		{
			return;
		}
		try
		{
			if (entry.WindowHandle != IntPtr.Zero)
			{
				if (Win32Interop.IsIconic(entry.WindowHandle))
				{
					Win32Interop.ShowWindow(entry.WindowHandle, 9);
				}
				else
				{
					Win32Interop.ShowWindow(entry.WindowHandle, 5);
				}
				Win32Interop.SetForegroundWindow(entry.WindowHandle);
			}
			else if (!string.IsNullOrWhiteSpace(entry.ExePath))
			{
				AppLauncher.Launch(entry.ExePath);
			}
		}
		catch
		{
		}
	}

	public void QuitEntry(TrayIconEntry entry)
	{
		if (entry == null)
		{
			return;
		}
		try
		{
			if (entry.WindowHandle != IntPtr.Zero)
			{
				Win32Interop.PostMessage(entry.WindowHandle, 16u, IntPtr.Zero, IntPtr.Zero);
				return;
			}
			string fileNameWithoutExtension = Path.GetFileNameWithoutExtension(entry.ExePath);
			if (string.IsNullOrWhiteSpace(fileNameWithoutExtension))
			{
				return;
			}
			Process[] processesByName = Process.GetProcessesByName(fileNameWithoutExtension);
			foreach (Process process in processesByName)
			{
				try
				{
					if (!process.CloseMainWindow())
					{
						process.Kill();
					}
				}
				catch
				{
				}
				finally
				{
					process.Dispose();
				}
			}
		}
		catch
		{
		}
	}

	public static bool MatchesTrayButtonName(string buttonName, TrayIconEntry entry)
	{
		if (string.IsNullOrWhiteSpace(buttonName) || entry == null)
		{
			return false;
		}
		string text = buttonName.Trim();
		if (!string.IsNullOrWhiteSpace(entry.Tooltip) && (text.Contains(entry.Tooltip, StringComparison.OrdinalIgnoreCase) || entry.Tooltip.Contains(text, StringComparison.OrdinalIgnoreCase)))
		{
			return true;
		}
		if (!string.IsNullOrWhiteSpace(entry.Name) && text.Contains(entry.Name, StringComparison.OrdinalIgnoreCase))
		{
			return true;
		}
		string fileNameWithoutExtension = Path.GetFileNameWithoutExtension(entry.ExePath ?? "");
		if (!string.IsNullOrWhiteSpace(fileNameWithoutExtension) && fileNameWithoutExtension.Length >= 3 && text.Contains(fileNameWithoutExtension, StringComparison.OrdinalIgnoreCase))
		{
			return true;
		}
		string[] array = fileNameWithoutExtension.Split(new char[3] { '-', '_', ' ' }, StringSplitOptions.RemoveEmptyEntries);
		foreach (string text2 in array)
		{
			if (text2.Length >= 4 && text.Contains(text2, StringComparison.OrdinalIgnoreCase))
			{
				return true;
			}
		}
		if (fileNameWithoutExtension.Equals("PanGPA", StringComparison.OrdinalIgnoreCase) && (text.Contains("GlobalProtect", StringComparison.OrdinalIgnoreCase) || text.Contains("Not Connected", StringComparison.OrdinalIgnoreCase)))
		{
			return true;
		}
		if (fileNameWithoutExtension.Equals("RadeonSoftware", StringComparison.OrdinalIgnoreCase) && (text.Contains("AMD", StringComparison.OrdinalIgnoreCase) || text.Contains("Radeon", StringComparison.OrdinalIgnoreCase)))
		{
			return true;
		}
		if (fileNameWithoutExtension.Equals("SecurityHealthSystray", StringComparison.OrdinalIgnoreCase) && text.Contains("Security", StringComparison.OrdinalIgnoreCase))
		{
			return true;
		}
		return false;
	}

	public List<TrayMenuAction> BuildAppContextMenu(TrayIconEntry entry, Action? onOpenTdLogin = null)
	{
		List<TrayMenuAction> list = new List<TrayMenuAction>();
		string exePath = entry.ExePath ?? "";
		string text = Path.GetFileNameWithoutExtension(exePath).ToLowerInvariant();
		list.Add(new TrayMenuAction("Buka / Fokus " + entry.Name, delegate
		{
			ActivateEntry(entry);
		}, IsSeparatorAfter: true));
		if (text.StartsWith("tailscale"))
		{
			list.Add(new TrayMenuAction("Sambungkan Tailscale (Up)", delegate
			{
				RunHiddenCli("tailscale", "up");
			}));
			list.Add(new TrayMenuAction("Putuskan Tailscale (Down)", delegate
			{
				RunHiddenCli("tailscale", "down");
			}));
			list.Add(new TrayMenuAction("Salin IP Tailscale ke Clipboard", delegate
			{
				CopyCliOutputToClipboard("tailscale", "ip -4");
			}));
			list.Add(new TrayMenuAction("Buka Tailscale Admin Console", delegate
			{
				OpenShellUri("https://login.tailscale.com/admin/machines");
			}, IsSeparatorAfter: true));
		}
		else
		{
			bool flag;
			switch (text)
			{
			case "telegram":
				if (onOpenTdLogin != null)
				{
					list.Add(new TrayMenuAction("Pengaturan Koneksi Telegram (TDLib)…", onOpenTdLogin, IsSeparatorAfter: true));
				}
				break;
			case "eguiproxy":
			case "egui":
				flag = true;
				goto IL_0191;
			default:
				{
					flag = false;
					goto IL_0191;
				}
				IL_0191:
				if (flag)
				{
					string egui = Path.Combine(Path.GetDirectoryName(exePath) ?? "", "egui.exe");
					list.Add(new TrayMenuAction("Buka Dasbor ESET Security", delegate
					{
						AppLauncher.Launch(File.Exists(egui) ? egui : exePath);
					}, IsSeparatorAfter: true));
					break;
				}
				switch (text)
				{
				case "pangpa":
					list.Add(new TrayMenuAction("Pengaturan VPN Windows", delegate
					{
						OpenShellUri("ms-settings:network-vpn");
					}, IsSeparatorAfter: true));
					break;
				case "securityhealthsystray":
					list.Add(new TrayMenuAction("Buka Windows Security", delegate
					{
						OpenShellUri("windowsdefender:");
					}));
					list.Add(new TrayMenuAction("Perlindungan Virus & Ancaman", delegate
					{
						OpenShellUri("windowsdefender://threat");
					}, IsSeparatorAfter: true));
					break;
				case "radeonsoftware":
					list.Add(new TrayMenuAction("Pengaturan Tampilan Windows", delegate
					{
						OpenShellUri("ms-settings:display");
					}, IsSeparatorAfter: true));
					break;
				case "brave":
				case "chrome":
				case "msedge":
					flag = true;
					goto IL_0314;
				default:
					{
						flag = false;
						goto IL_0314;
					}
					IL_0314:
					if (flag)
					{
						string privFlag = ((text == "msedge") ? "--inprivate" : "--incognito");
						list.Add(new TrayMenuAction("Jendela Baru", delegate
						{
							LaunchWithArgs(exePath, "--new-window");
						}));
						list.Add(new TrayMenuAction("Jendela Privat / Incognito", delegate
						{
							LaunchWithArgs(exePath, privFlag);
						}, IsSeparatorAfter: true));
					}
					break;
				}
				break;
			}
		}
		if (!string.IsNullOrWhiteSpace(entry.ExePath) && File.Exists(entry.ExePath))
		{
			list.Add(new TrayMenuAction("Buka Lokasi Berkas", delegate
			{
				try
				{
					Process.Start("explorer.exe", "/select,\"" + entry.ExePath + "\"");
				}
				catch
				{
				}
			}));
			list.Add(new TrayMenuAction("Mulai Ulang " + entry.Name, delegate
			{
				QuitEntry(entry);
				Task.Run(async delegate
				{
					await Task.Delay(700);
					AppLauncher.Launch(entry.ExePath);
					CaptureAsync();
				});
			}, IsSeparatorAfter: true));
		}
		list.Add(new TrayMenuAction("Tutup / Keluar " + entry.Name, delegate
		{
			QuitEntry(entry);
			CaptureAsync();
		}));
		return list;
	}

	private static void RunHiddenCli(string fileName, string args)
	{
		Task.Run(delegate
		{
			try
			{
				using Process process = Process.Start(new ProcessStartInfo(fileName, args)
				{
					CreateNoWindow = true,
					UseShellExecute = false
				});
				process?.WaitForExit(5000);
			}
			catch
			{
			}
		});
	}

	private static void CopyCliOutputToClipboard(string fileName, string args)
	{
		Task.Run(delegate
		{
			try
			{
				using Process process = Process.Start(new ProcessStartInfo(fileName, args)
				{
					CreateNoWindow = true,
					UseShellExecute = false,
					RedirectStandardOutput = true
				});
				if (process != null)
				{
					string output = process.StandardOutput.ReadToEnd().Trim();
					process.WaitForExit(3000);
					if (!string.IsNullOrWhiteSpace(output))
					{
						Application current = Application.Current;
						if (current != null)
						{
							((DispatcherObject)current).Dispatcher.BeginInvoke((Delegate)(Action)delegate
							{
								try
								{
									Clipboard.SetText(output);
								}
								catch
								{
								}
							}, Array.Empty<object>());
						}
					}
				}
			}
			catch
			{
			}
		});
	}

	private static void OpenShellUri(string uri)
	{
		try
		{
			Process.Start(new ProcessStartInfo(uri)
			{
				UseShellExecute = true
			});
		}
		catch
		{
		}
	}

	private static void LaunchWithArgs(string exePath, string args)
	{
		try
		{
			Process.Start(new ProcessStartInfo(exePath, args)
			{
				UseShellExecute = true
			});
		}
		catch
		{
		}
	}

	public static List<TrayIconEntry> CaptureRealTrayIcons()
	{
		List<TrayIconEntry> list = new List<TrayIconEntry>();
		Dictionary<string, (nint, string)> dictionary = new Dictionary<string, (nint, string)>(StringComparer.OrdinalIgnoreCase);
		Dictionary<string, (nint, string)> dictionary2 = new Dictionary<string, (nint, string)>(StringComparer.OrdinalIgnoreCase);
		Process[] processes = Process.GetProcesses();
		foreach (Process process in processes)
		{
			try
			{
				nint mainWindowHandle = process.MainWindowHandle;
				string text = "";
				try
				{
					text = process.MainModule?.FileName ?? "";
				}
				catch
				{
				}
				if (!string.IsNullOrEmpty(text) && (!dictionary.ContainsKey(text) || mainWindowHandle != IntPtr.Zero))
				{
					dictionary[text] = (mainWindowHandle, process.ProcessName);
				}
				if (!dictionary2.ContainsKey(process.ProcessName) || mainWindowHandle != IntPtr.Zero)
				{
					dictionary2[process.ProcessName] = (mainWindowHandle, text);
				}
			}
			catch
			{
			}
			finally
			{
				process.Dispose();
			}
		}
		HashSet<string> hashSet = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
		try
		{
			using RegistryKey registryKey = Registry.CurrentUser.OpenSubKey("Control Panel\\NotifyIconSettings");
			if (registryKey != null)
			{
				string[] subKeyNames = registryKey.GetSubKeyNames();
				foreach (string name in subKeyNames)
				{
					using RegistryKey registryKey2 = registryKey.OpenSubKey(name);
					if (registryKey2 == null)
					{
						continue;
					}
					string text2 = registryKey2.GetValue("ExecutablePath") as string;
					if (string.IsNullOrWhiteSpace(text2))
					{
						continue;
					}
					string text3 = ExpandKnownFolderPath(text2);
					string fileName = Path.GetFileName(text3);
					if (string.IsNullOrWhiteSpace(fileName) || IgnoredTrayExes.Contains(fileName))
					{
						continue;
					}
					string fileNameWithoutExtension = Path.GetFileNameWithoutExtension(fileName);
					nint windowHandle = IntPtr.Zero;
					bool flag = false;
					(nint, string) value2;
					if (dictionary.TryGetValue(text3, out var value))
					{
						flag = true;
						(windowHandle, _) = value;
					}
					else if (dictionary2.TryGetValue(fileNameWithoutExtension, out value2) && (string.IsNullOrEmpty(value2.Item2) || value2.Item2.Equals(text3, StringComparison.OrdinalIgnoreCase)))
					{
						flag = true;
						(windowHandle, _) = value2;
					}
					if (!flag)
					{
						continue;
					}
					string text4 = ((registryKey2.GetValue("InitialTooltip") as string) ?? "").Replace("\r", " ").Replace("\n", " ").Trim();
					string item = (string.IsNullOrEmpty(text4) ? text3 : (text3 + "|" + text4));
					if (hashSet.Add(item))
					{
						string name2 = FriendlyTrayLabel(fileNameWithoutExtension, text4, text3);
						byte[] iconPngBytes = ExtractIconPng(text3);
						list.Add(new TrayIconEntry(name2, text4, text3, windowHandle, iconPngBytes));
						if (list.Count >= 12)
						{
							break;
						}
					}
				}
			}
		}
		catch
		{
		}
		return list;
	}

	private static string FriendlyTrayLabel(string procKey, string tooltip, string exePath)
	{
		if (procKey.Equals("Telegram", StringComparison.OrdinalIgnoreCase))
		{
			return "Telegram";
		}
		if (procKey.Equals("eguiProxy", StringComparison.OrdinalIgnoreCase) || procKey.Equals("egui", StringComparison.OrdinalIgnoreCase))
		{
			return "ESET";
		}
		if (procKey.Equals("PanGPA", StringComparison.OrdinalIgnoreCase))
		{
			return "GlobalPrt";
		}
		if (procKey.Equals("RadeonSoftware", StringComparison.OrdinalIgnoreCase))
		{
			return "AMD";
		}
		if (procKey.Equals("SecurityHealthSystray", StringComparison.OrdinalIgnoreCase))
		{
			return "Security";
		}
		if (procKey.Equals("DeepSeek Harness", StringComparison.OrdinalIgnoreCase))
		{
			return "DeepSeek";
		}
		if (procKey.Equals("ChatGPT", StringComparison.OrdinalIgnoreCase))
		{
			return "ChatGPT";
		}
		if (procKey.Equals("brave", StringComparison.OrdinalIgnoreCase))
		{
			return "Brave";
		}
		if (procKey.StartsWith("tailscale", StringComparison.OrdinalIgnoreCase))
		{
			return "Tailscale";
		}
		if (procKey.Equals("powershell", StringComparison.OrdinalIgnoreCase) && !string.IsNullOrWhiteSpace(tooltip))
		{
			int num = tooltip.IndexOf('-');
			return ((num > 0) ? tooltip.Substring(0, num) : tooltip).Trim();
		}
		try
		{
			if (File.Exists(exePath))
			{
				FileVersionInfo versionInfo = FileVersionInfo.GetVersionInfo(exePath);
				if (!string.IsNullOrWhiteSpace(versionInfo.FileDescription) && versionInfo.FileDescription.Length <= 14)
				{
					return versionInfo.FileDescription.Trim();
				}
			}
		}
		catch
		{
		}
		return procKey;
	}

	private static byte[]? ExtractIconPng(string exePath)
	{
		try
		{
			if (Path.GetFileName(exePath).Equals("eguiProxy.exe", StringComparison.OrdinalIgnoreCase))
			{
				string text = Path.Combine(Path.GetDirectoryName(exePath) ?? "", "egui.exe");
				if (File.Exists(text))
				{
					exePath = text;
				}
			}
			string text2 = DockWindow.ResolveIconExecutablePath(exePath);
			if (string.IsNullOrEmpty(text2))
			{
				return null;
			}
			using Icon icon = Icon.ExtractAssociatedIcon(text2);
			if (icon == null)
			{
				return null;
			}
			using Bitmap bitmap = icon.ToBitmap();
			using MemoryStream memoryStream = new MemoryStream();
			bitmap.Save(memoryStream, ImageFormat.Png);
			return memoryStream.ToArray();
		}
		catch
		{
			return null;
		}
	}
}
