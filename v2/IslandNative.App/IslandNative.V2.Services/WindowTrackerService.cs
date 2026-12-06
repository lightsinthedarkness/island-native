using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using IslandNative.V2.Core;

namespace IslandNative.V2.Services;

public sealed class WindowTrackerService
{
	private static readonly HashSet<string> SkipClasses = new HashSet<string>(StringComparer.OrdinalIgnoreCase) { "Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Windows.UI.Core.CoreWindow", "ApplicationFrameWindow", "Open With Dummy Window Class For Interim Dialog" };

	private static readonly HashSet<string> SkipExes = new HashSet<string>(StringComparer.OrdinalIgnoreCase) { "IslandNative", "OpenWith", "TextInputHost", "SearchHost", "StartMenuExperienceHost" };

	public List<DockAppItem> Snapshot(IEnumerable<string> pinnedExePaths)
	{
		nint foregroundWindow = Win32Interop.GetForegroundWindow();
		List<(nint hwnd, string title, string exe)> running = new List<(nint, string, string)>();
		Win32Interop.EnumWindows(delegate(nint hwnd, nint _)
		{
			if (!Win32Interop.IsWindowVisible(hwnd))
			{
				return true;
			}
			StringBuilder stringBuilder = new StringBuilder(256);
			Win32Interop.GetWindowText(hwnd, stringBuilder, 256);
			string text = stringBuilder.ToString().Trim();
			if (string.IsNullOrEmpty(text) || text.Equals("Pick an app", StringComparison.OrdinalIgnoreCase))
			{
				return true;
			}
			StringBuilder stringBuilder2 = new StringBuilder(128);
			Win32Interop.GetClassName(hwnd, stringBuilder2, 128);
			if (SkipClasses.Contains(stringBuilder2.ToString()))
			{
				return true;
			}
			if (!Win32Interop.IsIconic(hwnd) && Win32Interop.GetWindowRect(hwnd, out var lpRect) && (lpRect.Width <= 0 || lpRect.Height <= 0))
			{
				return true;
			}
			Win32Interop.GetWindowThreadProcessId(hwnd, out var lpdwProcessId);
			string text2 = "";
			string item = "";
			try
			{
				using Process process = Process.GetProcessById((int)lpdwProcessId);
				item = process.ProcessName;
				text2 = process.MainModule?.FileName ?? "";
			}
			catch
			{
			}
			if (SkipExes.Contains(item))
			{
				return true;
			}
			if (!string.IsNullOrEmpty(text2))
			{
				running.Add((hwnd, text, text2));
			}
			return true;
		}, IntPtr.Zero);
		List<DockAppItem> list = new List<DockAppItem>();
		HashSet<string> hashSet = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
		foreach (string pin in pinnedExePaths)
		{
			if (!string.IsNullOrWhiteSpace(pin))
			{
				hashSet.Add(pin);
				(nint, string, string) tuple = running.FirstOrDefault<(nint, string, string)>(((nint hwnd, string title, string exe) r) => string.Equals(r.exe, pin, StringComparison.OrdinalIgnoreCase));
				string fileNameWithoutExtension = Path.GetFileNameWithoutExtension(pin);
				list.Add(new DockAppItem((tuple.Item1 != IntPtr.Zero) ? tuple.Item2 : fileNameWithoutExtension, pin, tuple.Item1, tuple.Item1 != IntPtr.Zero, IsPinned: true, tuple.Item1 != IntPtr.Zero && tuple.Item1 == foregroundWindow));
			}
		}
		foreach (var item2 in running)
		{
			if (hashSet.Add(item2.exe))
			{
				list.Add(new DockAppItem(item2.title, item2.exe, item2.hwnd, IsRunning: true, IsPinned: false, item2.hwnd == foregroundWindow));
			}
		}
		return list;
	}

	public static void FocusOrLaunch(DockAppItem app)
	{
		if (app.IsRunning && app.Hwnd != IntPtr.Zero)
		{
			if (Win32Interop.GetForegroundWindow() == app.Hwnd && !Win32Interop.IsIconic(app.Hwnd))
			{
				Win32Interop.ShowWindow(app.Hwnd, 6);
				return;
			}
			if (Win32Interop.IsIconic(app.Hwnd))
			{
				Win32Interop.ShowWindow(app.Hwnd, 9);
			}
			Win32Interop.SetForegroundWindow(app.Hwnd);
		}
		else
		{
			AppLauncher.Launch(app.ExePath);
		}
	}
}
