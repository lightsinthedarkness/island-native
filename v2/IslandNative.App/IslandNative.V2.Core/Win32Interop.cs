using System;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Forms;

namespace IslandNative.V2.Core;

public static class Win32Interop
{
	public struct RECT
	{
		public int Left;

		public int Top;

		public int Right;

		public int Bottom;

		public int Width => Right - Left;

		public int Height => Bottom - Top;
	}

	public struct POINT
	{
		public int X;

		public int Y;
	}

	public struct LASTINPUTINFO
	{
		public uint cbSize;

		public uint dwTime;
	}

	public struct APPBARDATA
	{
		public int cbSize;

		public nint hWnd;

		public uint uCallbackMessage;

		public uint uEdge;

		public RECT rc;

		public nint lParam;
	}

	public struct DWM_THUMBNAIL_PROPERTIES
	{
		public int dwFlags;

		public RECT rcDestination;

		public RECT rcSource;

		public byte opacity;

		[MarshalAs(UnmanagedType.Bool)]
		public bool fVisible;

		[MarshalAs(UnmanagedType.Bool)]
		public bool fSourceClientAreaOnly;
	}

	public delegate bool EnumWindowsProc(nint hWnd, nint lParam);

	public const int GWL_EXSTYLE = -20;

	public const int WS_EX_TOOLWINDOW = 128;

	public const int WS_EX_NOACTIVATE = 134217728;

	public const int WS_EX_TRANSPARENT = 32;

	public const int GWL_STYLE = -16;

	public const int WS_MAXIMIZE = 16777216;

	public const int SW_HIDE = 0;

	public const int SW_SHOW = 5;

	public const int SW_MINIMIZE = 6;

	public const int SW_SHOWNA = 8;

	public const int SW_RESTORE = 9;

	public const uint WM_CLOSE = 16u;

	public const int WM_NCHITTEST = 132;

	public const int HTTRANSPARENT = -1;

	public const int WM_HOTKEY = 786;

	public const uint MOD_ALT = 1u;

	public const uint MOD_CONTROL = 2u;

	public const uint ABM_GETSTATE = 4u;

	public const uint ABM_SETSTATE = 10u;

	public const int ABS_AUTOHIDE = 1;

	public const int DWMWA_USE_IMMERSIVE_DARK_MODE = 20;

	public const int DWMWA_WINDOW_CORNER_PREFERENCE = 33;

	public const int DWMWA_SYSTEMBACKDROP_TYPE = 38;

	public const int DWMSBT_MAINWINDOW = 2;

	private const int VK_LBUTTON = 0x01;

	[DllImport("user32.dll")]
	private static extern short GetAsyncKeyState(int vKey);

	public static bool IsLeftMouseButtonDown()
	{
		return (GetAsyncKeyState(VK_LBUTTON) & 0x8000) != 0;
	}

	public const int DWMSBT_TRANSIENTWINDOW = 3;

	public const uint MOUSEEVENTF_LEFTDOWN = 2u;

	public const uint MOUSEEVENTF_LEFTUP = 4u;

	public const uint MOUSEEVENTF_RIGHTDOWN = 8u;

	public const uint MOUSEEVENTF_RIGHTUP = 16u;

	public const uint KEYEVENTF_KEYUP = 2u;

	[DllImport("user32.dll")]
	public static extern int GetWindowLong(nint hWnd, int nIndex);

	[DllImport("user32.dll")]
	public static extern int SetWindowLong(nint hWnd, int nIndex, int dwNewLong);

	[DllImport("user32.dll")]
	public static extern nint GetForegroundWindow();

	[DllImport("user32.dll")]
	public static extern bool GetWindowRect(nint hWnd, out RECT lpRect);

	[DllImport("user32.dll")]
	public static extern bool GetCursorPos(out POINT lpPoint);

	[DllImport("user32.dll")]
	public static extern bool IsWindowVisible(nint hWnd);

	[DllImport("user32.dll")]
	public static extern bool IsIconic(nint hWnd);

	[DllImport("user32.dll")]
	public static extern bool ShowWindow(nint hWnd, int nCmdShow);

	[DllImport("user32.dll")]
	public static extern bool PostMessage(nint hWnd, uint msg, nint wParam, nint lParam);

	[DllImport("user32.dll")]
	public static extern bool SetForegroundWindow(nint hWnd);

	[DllImport("user32.dll")]
	public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, nint lParam);

	[DllImport("user32.dll")]
	public static extern uint GetWindowThreadProcessId(nint hWnd, out uint lpdwProcessId);

	[DllImport("user32.dll", CharSet = CharSet.Unicode)]
	public static extern int GetWindowText(nint hWnd, StringBuilder lpString, int nMaxCount);

	[DllImport("user32.dll", CharSet = CharSet.Unicode)]
	public static extern int GetClassName(nint hWnd, StringBuilder lpClassName, int nMaxCount);

	[DllImport("user32.dll", CharSet = CharSet.Unicode)]
	public static extern nint FindWindow(string? lpClassName, string? lpWindowName);

	[DllImport("user32.dll", CharSet = CharSet.Unicode)]
	public static extern nint FindWindowEx(nint parent, nint childAfter, string? lpClassName, string? lpWindowName);

	[DllImport("user32.dll")]
	public static extern bool SetCursorPos(int x, int y);

	[DllImport("user32.dll")]
	public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, nuint dwExtraInfo);

	[DllImport("user32.dll")]
	public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, nuint dwExtraInfo);

	[DllImport("user32.dll")]
	public static extern bool ClientToScreen(nint hWnd, ref POINT lpPoint);

	[DllImport("user32.dll")]
	public static extern nint SendMessageTimeout(nint hWnd, uint msg, nint wParam, nint lParam, uint fuFlags, uint uTimeout, out nint lpdwResult);

	[DllImport("kernel32.dll")]
	public static extern nint OpenProcess(uint dwDesiredAccess, bool bInheritHandle, uint dwProcessId);

	[DllImport("kernel32.dll")]
	public static extern nint VirtualAllocEx(nint hProcess, nint lpAddress, nuint dwSize, uint flAllocationType, uint flProtect);

	[DllImport("kernel32.dll")]
	public static extern bool VirtualFreeEx(nint hProcess, nint lpAddress, nuint dwSize, uint dwFreeType);

	[DllImport("kernel32.dll")]
	public static extern bool ReadProcessMemory(nint hProcess, nint lpBaseAddress, byte[] lpBuffer, nuint nSize, out nint lpNumberOfBytesRead);

	[DllImport("kernel32.dll")]
	public static extern bool CloseHandle(nint hObject);

	[DllImport("user32.dll")]
	public static extern bool RegisterHotKey(nint hWnd, int id, uint fsModifiers, uint vk);

	[DllImport("user32.dll")]
	public static extern bool UnregisterHotKey(nint hWnd, int id);

	[DllImport("user32.dll")]
	public static extern bool GetLastInputInfo(ref LASTINPUTINFO plii);

	public static double GetSystemIdleSeconds()
	{
		try
		{
			LASTINPUTINFO plii = new LASTINPUTINFO
			{
				cbSize = (uint)Marshal.SizeOf<LASTINPUTINFO>()
			};
			if (!GetLastInputInfo(ref plii))
			{
				return 0.0;
			}
			return (double)((uint)Environment.TickCount - plii.dwTime) / 1000.0;
		}
		catch
		{
			return 0.0;
		}
	}

	[DllImport("shell32.dll")]
	public static extern uint SHAppBarMessage(uint dwMessage, ref APPBARDATA pData);

	[DllImport("shell32.dll")]
	public static extern int SHQueryUserNotificationState(out int pquns);

	[DllImport("dwmapi.dll")]
	public static extern int DwmSetWindowAttribute(nint hwnd, int attr, ref int attrValue, int attrSize);

	[DllImport("dwmapi.dll")]
	public static extern int DwmRegisterThumbnail(nint dest, nint src, out nint thumb);

	[DllImport("dwmapi.dll")]
	public static extern int DwmUnregisterThumbnail(nint thumb);

	[DllImport("dwmapi.dll")]
	public static extern int DwmUpdateThumbnailProperties(nint hThumb, ref DWM_THUMBNAIL_PROPERTIES props);

	public static void MakeOverlayToolWindow(nint hwnd, bool noActivate = true)
	{
		if (hwnd != IntPtr.Zero)
		{
			int windowLong = GetWindowLong(hwnd, -20);
			windowLong |= 0x80;
			windowLong = ((!noActivate) ? (windowLong & -134217729) : (windowLong | 0x8000000));
			SetWindowLong(hwnd, -20, windowLong);
		}
	}

	public static void SetNoActivate(nint hwnd, bool noActivate)
	{
		MakeOverlayToolWindow(hwnd, noActivate);
	}

	public static void SetClickThrough(nint hwnd, bool clickThrough)
	{
		if (hwnd != IntPtr.Zero)
		{
			int windowLong = GetWindowLong(hwnd, -20);
			windowLong = ((!clickThrough) ? (windowLong & -33) : (windowLong | 0x20));
			SetWindowLong(hwnd, -20, windowLong);
		}
	}

	public static void EnableWin11MicaBackdrop(nint hwnd, bool acrylic = false)
	{
		if (hwnd != IntPtr.Zero)
		{
			int attrValue = 1;
			DwmSetWindowAttribute(hwnd, 20, ref attrValue, 4);
			int attrValue2 = (acrylic ? 3 : 2);
			DwmSetWindowAttribute(hwnd, 38, ref attrValue2, 4);
		}
	}

	public static bool IsForegroundFullscreen(nint ignoreHwnd)
	{
		try
		{
			if (SHQueryUserNotificationState(out var pquns) == 0 && (pquns == 3 || pquns == 4))
			{
				return true;
			}
			nint foregroundWindow = GetForegroundWindow();
			if (foregroundWindow == IntPtr.Zero || foregroundWindow == ignoreHwnd)
			{
				return false;
			}
			if ((GetWindowLong(foregroundWindow, -16) & 0x1000000) != 0)
			{
				return false;
			}
			if (!GetWindowRect(foregroundWindow, out var lpRect))
			{
				return false;
			}
			Rectangle bounds = Screen.FromHandle(foregroundWindow).Bounds;
			return lpRect.Left <= bounds.Left && lpRect.Top <= bounds.Top && lpRect.Right >= bounds.Right && lpRect.Bottom >= bounds.Bottom;
		}
		catch
		{
			return false;
		}
	}
}
