using System;
using System.CodeDom.Compiler;
using System.ComponentModel;
using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Markup;
using System.Windows.Media;
using IslandNative.V2.Core;

namespace IslandNative.V2.Views;

public class DockPreviewWindow : Window, IComponentConnector
{
	private const int DWM_TNP_RECTDESTINATION = 1;

	private const int DWM_TNP_VISIBLE = 8;

	private const int DWM_TNP_OPACITY = 4;

	private nint _thumbHandle = IntPtr.Zero;

	internal TextBlock TitleText;

	private bool _contentLoaded;

	public DockPreviewWindow()
	{
		InitializeComponent();
		base.SourceInitialized += delegate
		{
			Win32Interop.MakeOverlayToolWindow(new WindowInteropHelper(this).Handle);
		};
	}

	public void ShowForWindow(nint targetHwnd, string title, double anchorCenterX, double dockTopY)
	{
		if (targetHwnd == IntPtr.Zero)
		{
			HidePreview();
			return;
		}
		TitleText.Text = title;
		base.Left = Math.Max(8.0, anchorCenterX - base.Width / 2.0);
		base.Top = Math.Max(8.0, dockTopY - base.Height - 2.0);
		if (!base.IsVisible)
		{
			Show();
		}
		RegisterThumbnail(targetHwnd);
	}

	public void HidePreview()
	{
		UnregisterThumbnail();
		if (base.IsVisible)
		{
			Hide();
		}
	}

	private void RegisterThumbnail(nint srcHwnd)
	{
		UnregisterThumbnail();
		nint handle = new WindowInteropHelper(this).Handle;
		if (handle != IntPtr.Zero && Win32Interop.DwmRegisterThumbnail(handle, srcHwnd, out _thumbHandle) == 0 && _thumbHandle != IntPtr.Zero)
		{
			DpiScale dpi = VisualTreeHelper.GetDpi(this);
			int left = (int)Math.Round(16.0 * dpi.DpiScaleX);
			int top = (int)Math.Round(36.0 * dpi.DpiScaleY);
			int right = (int)Math.Round((base.Width - 16.0) * dpi.DpiScaleX);
			int bottom = (int)Math.Round((base.Height - 16.0) * dpi.DpiScaleY);
			Win32Interop.DWM_THUMBNAIL_PROPERTIES props = new Win32Interop.DWM_THUMBNAIL_PROPERTIES
			{
				dwFlags = 13,
				rcDestination = new Win32Interop.RECT
				{
					Left = left,
					Top = top,
					Right = right,
					Bottom = bottom
				},
				opacity = byte.MaxValue,
				fVisible = true
			};
			Win32Interop.DwmUpdateThumbnailProperties(_thumbHandle, ref props);
		}
	}

	private void UnregisterThumbnail()
	{
		if (_thumbHandle != IntPtr.Zero)
		{
			try
			{
				Win32Interop.DwmUnregisterThumbnail(_thumbHandle);
			}
			catch
			{
			}
			_thumbHandle = IntPtr.Zero;
		}
	}

	protected override void OnClosed(EventArgs e)
	{
		UnregisterThumbnail();
		base.OnClosed(e);
	}

	[DebuggerNonUserCode]
	[GeneratedCode("PresentationBuildTasks", "9.0.23.0")]
	public void InitializeComponent()
	{
		if (!_contentLoaded)
		{
			_contentLoaded = true;
			Uri resourceLocator = new Uri("/IslandNative;component/views/dockpreviewwindow.xaml", UriKind.Relative);
			Application.LoadComponent(this, resourceLocator);
		}
	}

	[DebuggerNonUserCode]
	[GeneratedCode("PresentationBuildTasks", "9.0.23.0")]
	[EditorBrowsable(EditorBrowsableState.Never)]
	void IComponentConnector.Connect(int connectionId, object target)
	{
		if (connectionId == 1)
		{
			TitleText = (TextBlock)target;
		}
		else
		{
			_contentLoaded = true;
		}
	}
}
