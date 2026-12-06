using System;
using System.CodeDom.Compiler;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Forms;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Shapes;
using System.Windows.Threading;
using IslandNative.V2.Core;
using IslandNative.V2.Services;

namespace IslandNative.V2.Views;

public class DockWindow : Window, IComponentConnector
{
	private readonly AppSettings _settings;

	private readonly WindowTrackerService _tracker;

	private readonly HardwareService _hardware;

	private readonly Action _openSettings;

	private readonly Action? _enforceTaskbar;

	private readonly DispatcherTimer _refreshTimer;

	private readonly DispatcherTimer _autoHideTimer;

	private readonly Dictionary<string, ImageSource?> _iconCache = new Dictionary<string, ImageSource>(StringComparer.OrdinalIgnoreCase);

	private readonly DockPreviewWindow _previewWindow = new DockPreviewWindow();

	private string _lastSignature = "";

	private DateTime _lastDockHoverAt = DateTime.UtcNow;

	private bool _contextMenuOpen;

	private double _baseTopDip;

	private double _currentSlideDip;

	private bool _isFullscreenHidden;

	private bool _isClickThroughApplied;

	internal Border DockShell;

	internal StackPanel AppIconsPanel;

	internal Ellipse NetDot;

	internal TextBlock WifiText;

	internal TextBlock BatText;

	internal TextBlock ClockText;

	private bool _contentLoaded;

	public DockWindow(AppSettings settings, WindowTrackerService tracker, HardwareService hardware, Action openSettings, Action? enforceTaskbar = null)
	{
		//IL_0075: Unknown result type (might be due to invalid IL or missing references)
		//IL_007a: Unknown result type (might be due to invalid IL or missing references)
		//IL_0092: Expected O, but got Unknown
		//IL_00aa: Unknown result type (might be due to invalid IL or missing references)
		//IL_00af: Unknown result type (might be due to invalid IL or missing references)
		//IL_00c4: Expected O, but got Unknown
		InitializeComponent();
		_settings = settings;
		_tracker = tracker;
		_hardware = hardware;
		_openSettings = openSettings;
		_enforceTaskbar = enforceTaskbar;
		base.SourceInitialized += delegate
		{
			Win32Interop.MakeOverlayToolWindow(new WindowInteropHelper(this).Handle);
			PositionBottomCenter();
		};
		_refreshTimer = new DispatcherTimer
		{
			Interval = TimeSpan.FromMilliseconds(1200L, 0L)
		};
		_refreshTimer.Tick += delegate
		{
			RefreshTick();
		};
		_autoHideTimer = new DispatcherTimer
		{
			Interval = TimeSpan.FromMilliseconds(30L, 0L)
		};
		_autoHideTimer.Tick += delegate
		{
			UpdateAutoHideTick();
		};
		base.SizeChanged += delegate
		{
			PositionBottomCenter();
		};
		base.MouseLeave += delegate
		{
			_previewWindow.HidePreview();
		};
		base.Closed += delegate
		{
			_refreshTimer.Stop();
			_autoHideTimer.Stop();
			_previewWindow.Close();
		};
		_refreshTimer.Start();
		_autoHideTimer.Start();
		RefreshThemeAndLayout();
		RefreshTick();
	}

	public static bool ShouldWakeFromBottomEdge(double cursorXDip, double cursorYDip, double screenBottomDip, double dockLeftDip, double dockWidthDip, bool isLeftMouseDown)
	{
		if (isLeftMouseDown)
		{
			return false;
		}
		if (cursorYDip < screenBottomDip - 2.0)
		{
			return false;
		}
		return cursorXDip >= dockLeftDip - 40.0 && cursorXDip <= dockLeftDip + dockWidthDip + 40.0;
	}

	public static (bool IsHidden, double TargetOpacity, double TargetSlideDip) ComputeAutoHideTarget(DockBehaviorMode mode, bool cursorActive, double msSinceHover, double dockHeightDip, int hideDelayMs = 0)
	{
		if (mode == DockBehaviorMode.Fixed)
		{
			return (IsHidden: false, TargetOpacity: 1.0, TargetSlideDip: 0.0);
		}
		if (cursorActive || msSinceHover < (double)hideDelayMs)
		{
			return (IsHidden: false, TargetOpacity: 1.0, TargetSlideDip: 0.0);
		}
		double num = ((dockHeightDip > 1.0) ? dockHeightDip : 76.0);
		if (mode != DockBehaviorMode.Peek)
		{
			return (IsHidden: true, TargetOpacity: 0.0, TargetSlideDip: num + 16.0);
		}
		return (IsHidden: true, TargetOpacity: 0.32, TargetSlideDip: Math.Max(48.0, num - 4.0));
	}

	private void UpdateAutoHideTick()
	{
		if (!_isFullscreenHidden && _settings.DockVisible)
		{
			System.Drawing.Rectangle rectangle = Screen.PrimaryScreen?.Bounds ?? new System.Drawing.Rectangle(0, 0, 1920, 1080);
			DpiScale dpi = VisualTreeHelper.GetDpi(this);
			bool flag = _contextMenuOpen;
			if (!flag && Win32Interop.GetCursorPos(out var lpPoint))
			{
				double cursorXDip = (double)lpPoint.X / dpi.DpiScaleX;
				double cursorYDip = (double)lpPoint.Y / dpi.DpiScaleY;
				double screenBottomDip = (double)rectangle.Bottom / dpi.DpiScaleY;
				double dockWidthDip = Math.Max(base.ActualWidth, 420.0);
				bool atBottomEdge = ShouldWakeFromBottomEdge(cursorXDip, cursorYDip, screenBottomDip, base.Left, dockWidthDip, Win32Interop.IsLeftMouseButtonDown());
				bool insideOpenDock = !_isClickThroughApplied && cursorXDip >= base.Left - 10.0 && cursorXDip <= base.Left + dockWidthDip + 10.0 && cursorYDip >= _baseTopDip - 10.0 && cursorYDip <= screenBottomDip;
				flag = atBottomEdge || insideOpenDock;
			}
			DateTime utcNow = DateTime.UtcNow;
			if (flag)
			{
				_lastDockHoverAt = utcNow;
			}
			double totalMilliseconds = (utcNow - _lastDockHoverAt).TotalMilliseconds;
			var (isHidden, targetOpacity, targetSlide) = ComputeAutoHideTarget(_settings.DockBehavior, flag, totalMilliseconds, base.ActualHeight, 0);
			if (isHidden)
			{
				_previewWindow.HidePreview();
			}
			if (isHidden != _isClickThroughApplied)
			{
				_isClickThroughApplied = isHidden;
				nint handle = new WindowInteropHelper(this).Handle;
				if (handle != IntPtr.Zero)
				{
					Win32Interop.SetClickThrough(handle, isHidden);
				}
			}
			_currentSlideDip += (targetSlide - _currentSlideDip) * 0.45;
			if (Math.Abs(targetSlide - _currentSlideDip) < 0.5)
			{
				_currentSlideDip = targetSlide;
			}
			double nextOpacity = base.Opacity + (targetOpacity - base.Opacity) * 0.45;
			if (Math.Abs(targetOpacity - nextOpacity) < 0.02)
			{
				nextOpacity = targetOpacity;
			}
			base.Opacity = nextOpacity;
			base.Top = _baseTopDip + _currentSlideDip;
			base.IsHitTestVisible = !isHidden && nextOpacity > 0.1;
		}
	}

	public void RefreshThemeAndLayout()
	{
		ThemePalette palette = _settings.GetPalette();
		DockShell.CornerRadius = new CornerRadius(palette.DockRadius);
		DockShell.Background = new SolidColorBrush(ParseWpfColor(palette.SurfaceHex, 238));
		_lastDockHoverAt = DateTime.UtcNow;
		PositionBottomCenter();
		UpdateAutoHideTick();
	}

	public static double ComputeDockTop(double workBottomDip, double? visibleTaskbarTopDip, double dockHeightDip, double gapDip = 6.0)
	{
		double num = workBottomDip;
		if (visibleTaskbarTopDip.HasValue && visibleTaskbarTopDip.Value > 100.0 && visibleTaskbarTopDip.Value < num)
		{
			num = visibleTaskbarTopDip.Value;
		}
		double num2 = ((dockHeightDip > 1.0) ? dockHeightDip : 76.0);
		return Math.Max(0.0, num - num2 - gapDip);
	}

	private void PositionBottomCenter()
	{
		Screen? primaryScreen = Screen.PrimaryScreen;
		System.Drawing.Rectangle rectangle = primaryScreen?.WorkingArea ?? new System.Drawing.Rectangle(0, 0, 1920, 1040);
		System.Drawing.Rectangle rectangle2 = primaryScreen?.Bounds ?? new System.Drawing.Rectangle(0, 0, 1920, 1080);
		DpiScale dpi = VisualTreeHelper.GetDpi(this);
		double num = (double)rectangle2.Width / dpi.DpiScaleX;
		double workBottomDip = (double)rectangle.Bottom / dpi.DpiScaleY;
		double? visibleTaskbarTopDip = null;
		try
		{
			nint num2 = Win32Interop.FindWindow("Shell_TrayWnd", null);
			if (num2 != IntPtr.Zero && Win32Interop.IsWindowVisible(num2) && Win32Interop.GetWindowRect(num2, out var lpRect) && lpRect.Height > 16 && lpRect.Top > rectangle2.Top + rectangle2.Height / 2 && lpRect.Top < rectangle2.Bottom)
			{
				visibleTaskbarTopDip = (double)lpRect.Top / dpi.DpiScaleY;
			}
		}
		catch
		{
		}
		double num3 = ((base.ActualWidth > 1.0) ? base.ActualWidth : 420.0);
		double dockHeightDip = ((base.ActualHeight > 1.0) ? base.ActualHeight : 76.0);
		base.Left = (double)rectangle2.Left / dpi.DpiScaleX + (num - num3) / 2.0;
		_baseTopDip = ComputeDockTop(workBottomDip, visibleTaskbarTopDip, dockHeightDip, 4.0);
		base.Top = _baseTopDip + _currentSlideDip;
	}

	private void RefreshTick()
	{
		HardwareSnapshot current = _hardware.Current;
		NetDot.Fill = new SolidColorBrush(current.WifiOnline ? System.Windows.Media.Color.FromRgb(52, 211, 153) : System.Windows.Media.Color.FromRgb(245, 158, 11));
		WifiText.Text = (current.WifiOnline ? "Wi-Fi" : "Offline");
		BatText.Text = (current.IsCharging ? $"⚡ {current.BatteryPercent}%" : $"{current.BatteryPercent}%");
		ClockText.Text = current.ClockText;
		_enforceTaskbar?.Invoke();
		PositionBottomCenter();
		if (_settings.AutoHideFullscreen)
		{
			bool flag = (_isFullscreenHidden = Win32Interop.IsForegroundFullscreen(new WindowInteropHelper(this).Handle));
			if (flag && base.Opacity > 0.01)
			{
				base.Opacity = 0.0;
				_previewWindow.HidePreview();
			}
			else if (!flag && _settings.DockBehavior == DockBehaviorMode.Fixed && base.Opacity < 0.99 && _settings.DockVisible)
			{
				base.Opacity = 1.0;
			}
		}
		else
		{
			_isFullscreenHidden = false;
		}
		List<DockAppItem> list = _tracker.Snapshot(_settings.DockPins);
		string text = string.Join("|", list.Select((DockAppItem a) => $"{a.ExePath}:{a.IsRunning}:{a.IsForeground}:{a.IsPinned}"));
		if (!(text == _lastSignature))
		{
			_lastSignature = text;
			RebuildAppIcons(list);
			((DispatcherObject)this).Dispatcher.BeginInvoke((DispatcherPriority)6, (Delegate)new Action(PositionBottomCenter));
		}
	}

	private void RebuildAppIcons(List<DockAppItem> apps)
	{
		AppIconsPanel.Children.Clear();
		SolidColorBrush solidColorBrush = new SolidColorBrush(ParseWpfColor(_settings.AccentHex, byte.MaxValue));
		foreach (DockAppItem app in apps.Take(10))
		{
			StackPanel container = new StackPanel
			{
				Width = 40.0,
				Margin = new Thickness(3.0, 0.0, 3.0, 0.0),
				Cursor = System.Windows.Input.Cursors.Hand,
				ToolTip = app.DisplayName
			};
			Border border = new Border
			{
				Width = 34.0,
				Height = 34.0,
				CornerRadius = new CornerRadius(9.0),
				Background = (app.IsForeground ? new SolidColorBrush(System.Windows.Media.Color.FromArgb(64, 96, 165, 250)) : new SolidColorBrush(System.Windows.Media.Color.FromArgb(40, byte.MaxValue, byte.MaxValue, byte.MaxValue))),
				BorderBrush = (app.IsForeground ? solidColorBrush : System.Windows.Media.Brushes.Transparent),
				BorderThickness = new Thickness(1.0)
			};
			ImageSource icon = GetIcon(app.ExePath);
			if (icon != null)
			{
				border.Child = new System.Windows.Controls.Image
				{
					Source = icon,
					Width = 22.0,
					Height = 22.0,
					Stretch = Stretch.Uniform
				};
			}
			else
			{
				border.Child = new TextBlock
				{
					Text = ((app.DisplayName.Length >= 2) ? app.DisplayName.Substring(0, 2).ToUpperInvariant() : "A"),
					Foreground = System.Windows.Media.Brushes.White,
					FontSize = 11.0,
					FontWeight = FontWeights.Bold,
					HorizontalAlignment = System.Windows.HorizontalAlignment.Center,
					VerticalAlignment = VerticalAlignment.Center
				};
			}
			System.Windows.Shapes.Rectangle element = new System.Windows.Shapes.Rectangle
			{
				Width = (app.IsForeground ? 14 : (app.IsRunning ? 5 : 0)),
				Height = 2.5,
				RadiusX = 1.2,
				RadiusY = 1.2,
				Margin = new Thickness(0.0, 3.0, 0.0, 0.0),
				Fill = (app.IsForeground ? solidColorBrush : new SolidColorBrush(System.Windows.Media.Color.FromArgb(150, 226, 232, 240)))
			};
			container.Children.Add(border);
			container.Children.Add(element);
			container.MouseEnter += delegate
			{
				//IL_007d: Unknown result type (might be due to invalid IL or missing references)
				//IL_0082: Unknown result type (might be due to invalid IL or missing references)
				//IL_0087: Unknown result type (might be due to invalid IL or missing references)
				if (_settings.DockWindowPreview && app.IsRunning && app.Hwnd != IntPtr.Zero)
				{
					System.Windows.Point val = container.TransformToAncestor(this).Transform(new System.Windows.Point(container.ActualWidth / 2.0, 0.0));
					_previewWindow.ShowForWindow(app.Hwnd, app.DisplayName, base.Left + val.X, base.Top + 12.0);
				}
				else
				{
					_previewWindow.HidePreview();
				}
			};
			container.MouseLeftButtonUp += delegate
			{
				_previewWindow.HidePreview();
				WindowTrackerService.FocusOrLaunch(app);
			};
			container.MouseRightButtonUp += delegate(object _, MouseButtonEventArgs e)
			{
				e.Handled = true;
				_previewWindow.HidePreview();
				OpenIconContextMenu(app);
			};
			AppIconsPanel.Children.Add(container);
		}
		if (apps.Count > 10)
		{
			Border element2 = new Border
			{
				CornerRadius = new CornerRadius(7.0),
				Background = new SolidColorBrush(System.Windows.Media.Color.FromArgb(30, byte.MaxValue, byte.MaxValue, byte.MaxValue)),
				Padding = new Thickness(7.0, 3.0, 7.0, 3.0),
				Margin = new Thickness(4.0, 0.0, 0.0, 4.0),
				VerticalAlignment = VerticalAlignment.Center,
				Child = new TextBlock
				{
					Text = $"+{apps.Count - 10}",
					Foreground = System.Windows.Media.Brushes.White,
					FontSize = 11.0,
					FontWeight = FontWeights.SemiBold
				}
			};
			AppIconsPanel.Children.Add(element2);
		}
	}

	private void OpenIconContextMenu(DockAppItem app)
	{
		ContextMenu contextMenu = new ContextMenu();
		contextMenu.Closed += delegate
		{
			_contextMenuOpen = false;
			_lastDockHoverAt = DateTime.UtcNow;
		};
		_contextMenuOpen = true;
		MenuItem menuItem = new MenuItem
		{
			Header = (app.IsRunning ? "Fokus Jendela" : "Jalankan Aplikasi")
		};
		menuItem.Click += delegate
		{
			WindowTrackerService.FocusOrLaunch(app);
		};
		contextMenu.Items.Add(menuItem);
		MenuItem menuItem2 = new MenuItem
		{
			Header = (app.IsPinned ? "Lepas dari Dock" : "Sematkan ke Dock")
		};
		menuItem2.Click += delegate
		{
			if (app.IsPinned)
			{
				_settings.DockPins.RemoveAll((string p) => p.Equals(app.ExePath, StringComparison.OrdinalIgnoreCase));
			}
			else if (!_settings.DockPins.Any((string p) => p.Equals(app.ExePath, StringComparison.OrdinalIgnoreCase)))
			{
				_settings.DockPins.Add(app.ExePath);
			}
			_settings.Save();
			_lastSignature = "";
			RefreshTick();
		};
		contextMenu.Items.Add(menuItem2);
		if (app.IsRunning && app.Hwnd != IntPtr.Zero)
		{
			MenuItem menuItem3 = new MenuItem
			{
				Header = "Tutup Jendela"
			};
			menuItem3.Click += delegate
			{
				Win32Interop.PostMessage(app.Hwnd, 16u, IntPtr.Zero, IntPtr.Zero);
			};
			contextMenu.Items.Add(menuItem3);
		}
		if (!string.IsNullOrEmpty(app.ExePath) && File.Exists(app.ExePath))
		{
			MenuItem menuItem4 = new MenuItem
			{
				Header = "Buka Lokasi Berkas"
			};
			menuItem4.Click += delegate
			{
				try
				{
					Process.Start("explorer.exe", "/select,\"" + app.ExePath + "\"");
				}
				catch
				{
				}
			};
			contextMenu.Items.Add(menuItem4);
		}
		contextMenu.IsOpen = true;
	}

	public static string? ResolveIconExecutablePath(string exePath)
	{
		if (string.IsNullOrWhiteSpace(exePath))
		{
			return null;
		}
		if (File.Exists(exePath))
		{
			return exePath;
		}
		if (AppLauncher.IsPackagedPath(exePath))
		{
			string path = System.IO.Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Microsoft", "WindowsApps");
			try
			{
				string text = exePath.Replace('/', '\\');
				string text2 = "\\WindowsApps\\";
				int num = text.IndexOf(text2, StringComparison.OrdinalIgnoreCase);
				if (num >= 0)
				{
					string text3 = text;
					int num2 = num + text2.Length;
					string text4 = text3.Substring(num2, text3.Length - num2);
					int num3 = text4.IndexOf('\\');
					string text5 = AppLauncher.ParsePackageFamilyName((num3 > 0) ? text4.Substring(0, num3) : text4);
					if (!string.IsNullOrEmpty(text5))
					{
						string path2 = System.IO.Path.Combine(path, text5);
						if (Directory.Exists(path2))
						{
							string text6 = Directory.GetFiles(path2, "*.exe").FirstOrDefault();
							if (!string.IsNullOrEmpty(text6))
							{
								return text6;
							}
						}
					}
				}
			}
			catch
			{
			}
			string fileName = System.IO.Path.GetFileName(exePath);
			string text7 = System.IO.Path.Combine(path, fileName);
			if (File.Exists(text7))
			{
				return text7;
			}
			if (fileName.Equals("WindowsTerminal.exe", StringComparison.OrdinalIgnoreCase))
			{
				string text8 = System.IO.Path.Combine(path, "wt.exe");
				if (File.Exists(text8))
				{
					return text8;
				}
			}
		}
		return null;
	}

	private ImageSource? GetIcon(string exePath)
	{
		//IL_003d: Unknown result type (might be due to invalid IL or missing references)
		if (string.IsNullOrEmpty(exePath))
		{
			return null;
		}
		if (_iconCache.TryGetValue(exePath, out ImageSource value))
		{
			return value;
		}
		ImageSource imageSource = null;
		try
		{
			string text = ResolveIconExecutablePath(exePath);
			if (!string.IsNullOrEmpty(text))
			{
				using Icon icon = System.Drawing.Icon.ExtractAssociatedIcon(text);
				if (icon != null)
				{
					imageSource = Imaging.CreateBitmapSourceFromHIcon(icon.Handle, Int32Rect.Empty, BitmapSizeOptions.FromEmptyOptions());
					((Freezable)imageSource).Freeze();
				}
			}
		}
		catch
		{
			imageSource = null;
		}
		_iconCache[exePath] = imageSource;
		return imageSource;
	}

	private void OnDockRightClick(object sender, MouseButtonEventArgs e)
	{
		ContextMenu contextMenu = new ContextMenu();
		contextMenu.Closed += delegate
		{
			_contextMenuOpen = false;
			_lastDockHoverAt = DateTime.UtcNow;
		};
		_contextMenuOpen = true;
		MenuItem menuItem = new MenuItem
		{
			Header = "Mode Dock: Selalu Tampil (Fixed)",
			IsCheckable = true,
			IsChecked = (_settings.DockBehavior == DockBehaviorMode.Fixed)
		};
		menuItem.Click += delegate
		{
			_settings.DockBehavior = DockBehaviorMode.Fixed;
			_settings.Save();
			RefreshThemeAndLayout();
		};
		MenuItem menuItem2 = new MenuItem
		{
			Header = "Mode Dock: Auto-Hide (Sembunyi Otomatis)",
			IsCheckable = true,
			IsChecked = (_settings.DockBehavior == DockBehaviorMode.AutoHide)
		};
		menuItem2.Click += delegate
		{
			_settings.DockBehavior = DockBehaviorMode.AutoHide;
			_settings.Save();
			_lastDockHoverAt = DateTime.UtcNow;
		};
		MenuItem menuItem3 = new MenuItem
		{
			Header = "Mode Dock: Peek (Tab Kecil di Bawah)",
			IsCheckable = true,
			IsChecked = (_settings.DockBehavior == DockBehaviorMode.Peek)
		};
		menuItem3.Click += delegate
		{
			_settings.DockBehavior = DockBehaviorMode.Peek;
			_settings.Save();
			_lastDockHoverAt = DateTime.UtcNow;
		};
		MenuItem menuItem4 = new MenuItem
		{
			Header = "Pengaturan IslandNative v2…"
		};
		menuItem4.Click += delegate
		{
			_openSettings();
		};
		contextMenu.Items.Add(menuItem);
		contextMenu.Items.Add(menuItem2);
		contextMenu.Items.Add(menuItem3);
		contextMenu.Items.Add(new Separator());
		contextMenu.Items.Add(menuItem4);
		contextMenu.IsOpen = true;
	}

	private static System.Windows.Media.Color ParseWpfColor(string hex, byte alpha)
	{
		try
		{
			System.Windows.Media.Color color = (System.Windows.Media.Color)System.Windows.Media.ColorConverter.ConvertFromString(hex);
			return System.Windows.Media.Color.FromArgb(alpha, color.R, color.G, color.B);
		}
		catch
		{
			return System.Windows.Media.Color.FromArgb(alpha, 35, 40, 54);
		}
	}

	[DebuggerNonUserCode]
	[GeneratedCode("PresentationBuildTasks", "9.0.23.0")]
	public void InitializeComponent()
	{
		if (!_contentLoaded)
		{
			_contentLoaded = true;
			Uri resourceLocator = new Uri("/IslandNative;component/views/dockwindow.xaml", UriKind.Relative);
			System.Windows.Application.LoadComponent(this, resourceLocator);
		}
	}

	[DebuggerNonUserCode]
	[GeneratedCode("PresentationBuildTasks", "9.0.23.0")]
	[EditorBrowsable(EditorBrowsableState.Never)]
	void IComponentConnector.Connect(int connectionId, object target)
	{
		switch (connectionId)
		{
		case 1:
			DockShell = (Border)target;
			DockShell.MouseRightButtonUp += OnDockRightClick;
			break;
		case 2:
			AppIconsPanel = (StackPanel)target;
			break;
		case 3:
			NetDot = (Ellipse)target;
			break;
		case 4:
			WifiText = (TextBlock)target;
			break;
		case 5:
			BatText = (TextBlock)target;
			break;
		case 6:
			ClockText = (TextBlock)target;
			break;
		default:
			_contentLoaded = true;
			break;
		}
	}
}
