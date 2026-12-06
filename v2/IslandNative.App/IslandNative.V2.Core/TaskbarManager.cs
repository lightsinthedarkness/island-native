using System;
using System.Runtime.InteropServices;

namespace IslandNative.V2.Core;

public sealed class TaskbarManager : IDisposable
{
	private bool _hidden;

	public bool IsHidden => _hidden;

	public void SetHidden(bool hide)
	{
		if (hide == _hidden)
		{
			return;
		}
		try
		{
			nint num = Win32Interop.FindWindow("Shell_TrayWnd", null);
			if (num != IntPtr.Zero)
			{
				Win32Interop.APPBARDATA pData = new Win32Interop.APPBARDATA
				{
					cbSize = Marshal.SizeOf<Win32Interop.APPBARDATA>(),
					hWnd = num
				};
				if (hide)
				{
					pData.lParam = 1;
					Win32Interop.SHAppBarMessage(10u, ref pData);
					Win32Interop.ShowWindow(num, 0);
					SetSecondaryTraysVisible(visible: false);
					_hidden = true;
				}
				else
				{
					Restore();
				}
			}
		}
		catch
		{
		}
	}

	public void EnforceHiddenIfNeeded()
	{
		if (!_hidden)
		{
			return;
		}
		try
		{
			nint num = Win32Interop.FindWindow("Shell_TrayWnd", null);
			if (num != IntPtr.Zero && Win32Interop.IsWindowVisible(num))
			{
				Win32Interop.ShowWindow(num, 0);
			}
			SetSecondaryTraysVisible(visible: false);
		}
		catch
		{
		}
	}

	public void Restore()
	{
		try
		{
			nint num = Win32Interop.FindWindow("Shell_TrayWnd", null);
			if (num != IntPtr.Zero)
			{
				Win32Interop.APPBARDATA pData = new Win32Interop.APPBARDATA
				{
					cbSize = Marshal.SizeOf<Win32Interop.APPBARDATA>(),
					hWnd = num,
					lParam = IntPtr.Zero
				};
				Win32Interop.SHAppBarMessage(10u, ref pData);
				Win32Interop.ShowWindow(num, 5);
				SetSecondaryTraysVisible(visible: true);
				_hidden = false;
			}
		}
		catch
		{
		}
	}

	private static void SetSecondaryTraysVisible(bool visible)
	{
		nint num = IntPtr.Zero;
		while (true)
		{
			num = Win32Interop.FindWindowEx(IntPtr.Zero, num, "Shell_SecondaryTrayWnd", null);
			if (num != IntPtr.Zero)
			{
				Win32Interop.ShowWindow(num, visible ? 5 : 0);
				continue;
			}
			break;
		}
	}

	public void Dispose()
	{
		if (_hidden)
		{
			Restore();
		}
	}
}
