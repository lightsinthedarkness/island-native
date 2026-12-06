using System;
using System.CodeDom.Compiler;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Forms;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Threading;
using IslandNative.V2.Core;
using IslandNative.V2.Services;
using Microsoft.Win32;
using SkiaSharp;
using SkiaSharp.Views.Desktop;
using SkiaSharp.Views.WPF;

namespace IslandNative.V2.Views;

public class NotchWindow : Window, IComponentConnector
{
	private const float WindowPadTop = 8f;

	private const int HotKeyToggleTaskbar = 9001;

	private const int HotKeyToggleNotch = 9002;

	private const int HotKeyQuit = 9003;

	private const int HotKeyCommandBar = 9004;

	private readonly AppSettings _settings;

	private readonly MediaService _media;

	private readonly AudioFftService _fft;

	private readonly NotificationService _notifs;

	private readonly HardwareService _hardware;

	private readonly TdLibService _tdLib;

	private readonly TelegramUiaService _tgUia;

	private readonly LyricsService _lyrics;

	private readonly AgentPipeService _agentPipe;

	private readonly ShelfClipboardService _shelf;

	private readonly SystemHudService _systemHud;

	private readonly WeatherTodoService _weatherTodo;

	private readonly WindowTrackerService _windowTracker;

	private readonly BotCompanionService _botCompanion;

	private readonly DeviceAlertService _deviceAlerts;

	private readonly PrivacyMonitorService _privacy;

	private readonly LocalShareService _localShare;

	private readonly Action _openSettings;

	private readonly Action _openTdLogin;

	private readonly Action _toggleTaskbar;

	private readonly Action _toggleNotch;

	private readonly DynamicIslandStateMachine _sm = new DynamicIslandStateMachine();

	private readonly AnimatedNotchGeometry _geom = new AnimatedNotchGeometry();

	private readonly TrayPanelService _trayPanel = new TrayPanelService();

	private readonly Dictionary<string, SKBitmap> _trayBmpCache = new Dictionary<string, SKBitmap>();

	private readonly DispatcherTimer _tickTimer;

	private readonly Stopwatch _frameClock = Stopwatch.StartNew();

	private SKBitmap? _cachedArt;

	private byte[]? _cachedArtBytes;

	private AgentApprovalRequest? _pendingApproval;

	private float _botLookX;

	private float _botLookY;

	private float _pulsePhase;

	private float _botAnimTime;

	private double _lastBotFrameTime;

	private DateTime _botHappyUntil = DateTime.MinValue;

	private bool _botHovered;

	private DateTime _lastSlowTick = DateTime.MinValue;

	private DateTime _lastClickAt = DateTime.MinValue;

	private int _focusRemainSec = 1500;

	private bool _focusRunning;

	private DateTime _lastFocusTick = DateTime.UtcNow;

	private bool _shelfShowClipboard;

	private bool _trayShowIcons;

	private int _trayNotifPage;

	private DateTime _calendarMonth = new DateTime(DateTime.Today.Year, DateTime.Today.Month, 1);

	private SKRect _rectMainPill;

	private SKRect _rectSplitPill;

	private SKRect _rectCloseBtn;

	private SKRect _rectPrevBtn;

	private SKRect _rectPlayBtn;

	private SKRect _rectNextBtn;

	private SKRect _rectMediaSeekBar;

	private SKRect _rectMediaSeekTrack;

	private SKRect _rectCtrlMuteBtn;

	private SKRect _rectCtrlVolBar;

	private SKRect _rectCtrlBrightBar;

	private SKRect _rectCtrlMicBtn;

	private SKRect _rectCtrlSnipBtn;

	private SKRect _rectCtrlTaskbarBtn;

	private SKRect _rectCtrlCmdBtn;

	private SKRect _rectFocusPlay;

	private SKRect _rectFocusReset;

	private SKRect _rectApproveDeny;

	private SKRect _rectApproveAlways;

	private SKRect _rectApproveAllow;

	private SKRect _rectTabShelf;

	private SKRect _rectTabClipboard;

	private SKRect _rectShelfClear;

	private SKRect _rectShelfPickFile;

	private SKRect _rectShelfCloseQr;

	private SKRect _rectShelfCopyQrUrl;

	private readonly List<(SKRect rect, string filePath)> _shelfQrBtnRects = new List<(SKRect, string)>();

	private readonly List<(SKRect rect, string clipText)> _clipPinBtnRects = new List<(SKRect, string)>();

	private SKRect _rectCalPrev;

	private SKRect _rectCalNext;

	private SKRect _rectCalToday;

	private SKRect _rectCalWeatherCard;

	private SKRect _rectCalAddTodoBtn;

	private SKRect _rectWellnessDone;

	private SKRect _rectWellnessSnooze;

	private readonly List<(SKRect rect, string todoId)> _todoRowRects = new List<(SKRect, string)>();

	private readonly List<(SKRect rect, CommandResult cmd)> _commandResultRects = new List<(SKRect, CommandResult)>();

	private List<CommandResult> _commandResults = new List<CommandResult>();

	private int _commandSelectedIndex;

	private readonly List<(SKRect rect, string text)> _quickChipRects = new List<(SKRect, string)>();

	private readonly List<(SKRect rect, string payload, bool isFile)> _shelfItemRects = new List<(SKRect, string, bool)>();

	private readonly List<(SKRect rect, int mode)> _panelTabRects = new List<(SKRect, int)>();

	private readonly List<(SKRect rect, TrayIconEntry entry)> _trayTileRects = new List<(SKRect, TrayIconEntry)>();

	private readonly List<(SKRect rect, NotificationItem item)> _trayNotifRects = new List<(SKRect, NotificationItem)>();

	private SKRect _rectPanelCloseBtn;

	private SKRect _rectTrayTabNotifs;

	private SKRect _rectTrayTabIcons;

	private SKRect _rectTrayRefresh;

	private SKRect _rectTrayPrevPage;

	private SKRect _rectTrayNextPage;

	internal Grid RootGrid;

	internal SKElement Canvas;

	internal Border InlineReplyHost;

	internal TextBlock InlineReplyPlaceholder;

	internal System.Windows.Controls.TextBox InlineReplyBox;

	internal System.Windows.Controls.Button InlineSendBtn;

	internal Border CommandBarHost;

	internal TextBlock CommandBarPlaceholder;

	internal System.Windows.Controls.TextBox CommandBarBox;

	private bool _contentLoaded;

	internal IslandSurface CurrentSurfaceForTest => _sm.CurrentSurface;

	public NotchWindow(AppSettings settings, MediaService media, AudioFftService fft, NotificationService notifs, HardwareService hardware, TdLibService tdLib, TelegramUiaService tgUia, LyricsService lyrics, AgentPipeService agentPipe, ShelfClipboardService shelf, Action openSettings, Action openTdLogin, Action toggleTaskbar, Action toggleNotch, SystemHudService? systemHud = null, WeatherTodoService? weatherTodo = null, WindowTrackerService? windowTracker = null, BotCompanionService? botCompanion = null, DeviceAlertService? deviceAlerts = null, PrivacyMonitorService? privacy = null, LocalShareService? localShare = null)
	{
		//IL_038b: Unknown result type (might be due to invalid IL or missing references)
		//IL_0390: Unknown result type (might be due to invalid IL or missing references)
		//IL_03a8: Expected O, but got Unknown
		InitializeComponent();
		_settings = settings;
		_media = media;
		_fft = fft;
		_notifs = notifs;
		_hardware = hardware;
		_tdLib = tdLib;
		_tgUia = tgUia;
		_lyrics = lyrics;
		_agentPipe = agentPipe;
		_shelf = shelf;
		_systemHud = systemHud ?? new SystemHudService(startListeners: false);
		_weatherTodo = weatherTodo ?? new WeatherTodoService();
		_windowTracker = windowTracker ?? new WindowTrackerService();
		_botCompanion = botCompanion ?? new BotCompanionService();
		_deviceAlerts = deviceAlerts ?? new DeviceAlertService(startWatchers: false);
		_privacy = privacy ?? new PrivacyMonitorService(startPolling: false);
		_localShare = localShare ?? new LocalShareService();
		_openSettings = openSettings;
		_openTdLogin = openTdLogin;
		_toggleTaskbar = toggleTaskbar;
		_toggleNotch = toggleNotch;
		_media.MediaChanged += delegate(MediaSnapshot snap)
		{
			((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
			{
				_sm.SetMediaActive(snap.IsActive);
				UpdateAlbumArtCache(snap.ThumbnailBytes);
				if (_settings.LyricsEnabled && snap.IsActive)
				{
					_lyrics.EnsureLyricsAsync(snap.Title, snap.Artist);
				}
				SyncTargetShape();
			}, Array.Empty<object>());
		};
		_notifs.NotificationArrived += delegate(NotificationItem item)
		{
			((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
			{
				_sm.PushNotification(item, DateTime.UtcNow);
				if (_settings.SfxEnabled)
				{
					SfxService.PlayAlertChime();
				}
				SyncTargetShape();
				Canvas.InvalidateVisual();
			}, Array.Empty<object>());
		};
		_tdLib.DirectMessageArrived += delegate(NotificationItem item)
		{
			((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
			{
				_notifs.RecordHistory(item);
				_sm.PushNotification(item, DateTime.UtcNow);
				if (_settings.SfxEnabled)
				{
					SfxService.PlayAlertChime();
				}
				SyncTargetShape();
				Canvas.InvalidateVisual();
			}, Array.Empty<object>());
		};
		_tgUia.ChatNotificationArrived += delegate(NotificationItem item)
		{
			((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
			{
				_notifs.RecordHistory(item);
				_sm.PushNotification(item, DateTime.UtcNow);
				if (_settings.SfxEnabled)
				{
					SfxService.PlayAlertChime();
				}
				SyncTargetShape();
				Canvas.InvalidateVisual();
			}, Array.Empty<object>());
		};
		_notifs.HistoryChanged += delegate
		{
			((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
			{
				Canvas.InvalidateVisual();
			}, Array.Empty<object>());
		};
		_agentPipe.ActivityChanged += delegate(AgentActivityState act)
		{
			((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
			{
				_sm.SetAgentActive(act.IsActive);
				SyncTargetShape();
				Canvas.InvalidateVisual();
			}, Array.Empty<object>());
		};
		_agentPipe.ApprovalRequested += delegate(AgentApprovalRequest req)
		{
			((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
			{
				_pendingApproval?.Resolve(AgentDecision.Deny);
				_pendingApproval = req;
				_sm.SetApprovalPending(pending: true);
				SyncTargetShape();
				Canvas.InvalidateVisual();
			}, Array.Empty<object>());
		};
		_shelf.Changed += delegate
		{
			((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
			{
				Canvas.InvalidateVisual();
			}, Array.Empty<object>());
		};
		_privacy.Changed += delegate
		{
			((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
			{
				Canvas.InvalidateVisual();
			}, Array.Empty<object>());
		};
		_localShare.Changed += delegate
		{
			((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
			{
				Canvas.InvalidateVisual();
			}, Array.Empty<object>());
		};
		_weatherTodo.Changed += delegate
		{
			((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
			{
				Canvas.InvalidateVisual();
			}, Array.Empty<object>());
		};
		_systemHud.HudChanged += delegate(HudEvent ev)
		{
			((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
			{
				_sm.PushHud(ev, DateTime.UtcNow);
				SyncTargetShape();
				Canvas.InvalidateVisual();
			}, Array.Empty<object>());
		};
		_botCompanion.WellnessReminderDue += delegate
		{
			((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
			{
				if (_settings.WellnessReminderEnabled)
				{
					_sm.PushDeviceAlert(DeviceAlertService.CreateWellnessReminder(DateTime.UtcNow), DateTime.UtcNow);
					if (_settings.SfxEnabled)
					{
						SfxService.PlayAlertChime();
					}
					SyncTargetShape();
					Canvas.InvalidateVisual();
				}
			}, Array.Empty<object>());
		};
		_deviceAlerts.AlertRaised += delegate(DeviceAlertEvent ev)
		{
			((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
			{
				if (_settings.DeviceAlertsEnabled || ev.Kind == DeviceAlertKind.WellnessReminder)
				{
					_sm.PushDeviceAlert(ev, DateTime.UtcNow);
					if (_settings.SfxEnabled)
					{
						SfxService.PlayAlertChime();
					}
					DeviceAlertKind kind = ev.Kind;
					if (((uint)kind <= 1u || kind == DeviceAlertKind.BatteryLow) ? true : false)
					{
						_notifs.RecordHistory(new NotificationItem("dev_" + ev.TimestampUtc.Ticks, "Perangkat", ev.Title, ev.Subtitle, DateTime.Now, IsChat: false, ev.AccentHex, 0L));
					}
					SyncTargetShape();
					Canvas.InvalidateVisual();
				}
			}, Array.Empty<object>());
		};
		_trayPanel.Updated += delegate
		{
			((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
			{
				foreach (SKBitmap value in _trayBmpCache.Values)
				{
					value.Dispose();
				}
				_trayBmpCache.Clear();
				Canvas.InvalidateVisual();
			}, Array.Empty<object>());
		};
		base.SourceInitialized += delegate
		{
			nint handle = new WindowInteropHelper(this).Handle;
			Win32Interop.MakeOverlayToolWindow(handle);
			HwndSource.FromHwnd(handle)?.AddHook(WndProc);
			uint fsModifiers = 3u;
			Win32Interop.RegisterHotKey(handle, 9001, fsModifiers, 84u);
			Win32Interop.RegisterHotKey(handle, 9003, fsModifiers, 81u);
			Win32Interop.RegisterHotKey(handle, 9004, fsModifiers, 32u);
			PositionTopCenter();
		};
		IslandShape islandShape = _sm.ComputeShape(_settings);
		_geom.SetTarget(islandShape.Width, islandShape.Height, islandShape.Radius, NotchSpring.Appear, immediate: true);
		_tickTimer = new DispatcherTimer
		{
			Interval = TimeSpan.FromMilliseconds(40L, 0L)
		};
		_tickTimer.Tick += OnLogicTick;
		base.Closed += delegate
		{
			_tickTimer.Stop();
			CompositionTarget.Rendering -= OnFrameRendering;
			nint handle = new WindowInteropHelper(this).Handle;
			if (handle != IntPtr.Zero)
			{
				Win32Interop.UnregisterHotKey(handle, 9001);
				Win32Interop.UnregisterHotKey(handle, 9003);
				Win32Interop.UnregisterHotKey(handle, 9004);
			}
		};
		CompositionTarget.Rendering += OnFrameRendering;
		_tickTimer.Start();
	}

	public void RefreshThemeAndLayout()
	{
		if (!_settings.NotchAutoHide && _sm.CurrentSurface == IslandSurface.Tucked)
		{
			_sm.Untuck(DateTime.UtcNow);
		}
		PositionTopCenter();
		SyncTargetShape();
		Canvas.InvalidateVisual();
	}

	public void OpenTrayPanel()
	{
		if (!base.IsVisible)
		{
			Show();
		}
		_trayShowIcons = false;
		_sm.OpenPanel(6);
		SyncTargetShape();
		Canvas.InvalidateVisual();
	}

	public void OpenCommandBar(string prefill = "")
	{
		if (!base.IsVisible)
		{
			Show();
		}
		_sm.OpenCommandBar();
		_commandSelectedIndex = 0;
		CommandBarBox.Text = prefill;
		RefreshCommandResults(prefill);
		SyncTargetShape();
		nint handle = new WindowInteropHelper(this).Handle;
		if (handle != IntPtr.Zero)
		{
			Win32Interop.SetNoActivate(handle, noActivate: false);
		}
		Activate();
		CommandBarBox.Focus();
		CommandBarBox.CaretIndex = CommandBarBox.Text.Length;
		Canvas.InvalidateVisual();
	}

	private void RefreshCommandResults(string query)
	{
		List<DockAppItem> apps = _windowTracker.Snapshot(_settings.DockPins);
		_commandResults = CommandPaletteService.Evaluate(query, apps);
		_commandSelectedIndex = Math.Clamp(_commandSelectedIndex, 0, Math.Max(0, _commandResults.Count - 1));
	}

	private void PositionTopCenter()
	{
		Rectangle rectangle = Screen.PrimaryScreen?.Bounds ?? new Rectangle(0, 0, 1920, 1080);
		DpiScale dpi = VisualTreeHelper.GetDpi(this);
		double num = (double)rectangle.Width / dpi.DpiScaleX;
		base.Left = (double)rectangle.Left / dpi.DpiScaleX + (num - base.Width) / 2.0;
		base.Top = 0.0;
	}

	private void SyncTargetShape()
	{
		IslandShape islandShape = _sm.ComputeShape(_settings);
		_geom.SetTarget(islandShape.Width, islandShape.Height, islandShape.Radius, _sm.LastSpring);
		UpdateInlineReplyOverlay();
	}

	private void UpdateInlineReplyOverlay()
	{
		bool num = _sm.CurrentSurface == IslandSurface.NotifExpanded && (_sm.ActiveNotification?.IsChat ?? false);
		bool flag = _sm.CurrentSurface == IslandSurface.CommandBar;
		if (num)
		{
			InlineReplyHost.Visibility = Visibility.Visible;
			InlineReplyHost.Width = 436.0;
			InlineReplyHost.Margin = new Thickness(0.0, 112.0, 0.0, 0.0);
			InlineReplyPlaceholder.Text = "Balas ke " + _sm.ActiveNotification?.Sender + "…";
			InlineReplyPlaceholder.Visibility = ((!string.IsNullOrEmpty(InlineReplyBox.Text)) ? Visibility.Collapsed : Visibility.Visible);
		}
		else
		{
			InlineReplyHost.Visibility = Visibility.Collapsed;
			InlineReplyBox.Clear();
		}
		if (flag)
		{
			CommandBarHost.Visibility = Visibility.Visible;
			CommandBarHost.Width = 448.0;
			CommandBarHost.Margin = new Thickness(0.0, 22.0, 0.0, 0.0);
			CommandBarPlaceholder.Visibility = ((!string.IsNullOrEmpty(CommandBarBox.Text)) ? Visibility.Collapsed : Visibility.Visible);
		}
		else
		{
			CommandBarHost.Visibility = Visibility.Collapsed;
			CommandBarBox.Clear();
		}
		if (!num && !flag)
		{
			nint handle = new WindowInteropHelper(this).Handle;
			if (handle != IntPtr.Zero)
			{
				Win32Interop.SetNoActivate(handle, noActivate: true);
			}
		}
	}

	private void OnLogicTick(object? sender, EventArgs e)
	{
		DateTime utcNow = DateTime.UtcNow;
		if (_focusRunning && (utcNow - _lastFocusTick).TotalSeconds >= 1.0)
		{
			_lastFocusTick = utcNow;
			if (_focusRemainSec > 0)
			{
				_focusRemainSec--;
			}
			else
			{
				_focusRunning = false;
				_sm.SetTimerActive(active: false);
				if (_settings.LivingBotEnabled)
				{
					_botCompanion.TriggerCelebration(3.0, utcNow);
				}
				_notifs.TriggerSampleNotification(isChat: false);
			}
		}
		bool runSlowChecks = (utcNow - _lastSlowTick).TotalMilliseconds >= 250.0;
		if (runSlowChecks)
		{
			_lastSlowTick = utcNow;
			_botCompanion.UpdateTick(Win32Interop.GetSystemIdleSeconds(), utcNow, _settings.LivingBotEnabled, _settings.WellnessReminderEnabled);
			if (_pendingApproval != null && (utcNow - _pendingApproval.CreatedAt).TotalSeconds >= (double)_pendingApproval.TimeoutSeconds)
			{
				ResolveApproval(AgentDecision.Deny);
			}
			try
			{
				if (System.Windows.Clipboard.ContainsText())
				{
					_shelf.RecordClipboardText(System.Windows.Clipboard.GetText());
				}
			}
			catch
			{
			}
			if (_settings.AutoHideFullscreen)
			{
				bool flag = Win32Interop.IsForegroundFullscreen(new WindowInteropHelper(this).Handle);
				if (flag && base.Opacity > 0.01)
				{
					base.Opacity = 0.0;
				}
				else if (!flag && base.Opacity < 0.99 && _settings.NotchVisible)
				{
					base.Opacity = _settings.NotchOpacity;
				}
			}
		}
		IslandSurface currentSurface = _sm.CurrentSurface;
		_sm.Tick(utcNow, _settings, InlineReplyBox.IsFocused);
		if (_sm.CurrentSurface != currentSurface)
		{
			SyncTargetShape();
		}
		if (Win32Interop.GetCursorPos(out var lpPoint))
		{
			DpiScale dpi = VisualTreeHelper.GetDpi(this);
			double cursorXDip = (double)lpPoint.X / dpi.DpiScaleX;
			double cursorYDip = (double)lpPoint.Y / dpi.DpiScaleY;
			if (_sm.CurrentSurface == IslandSurface.Tucked && _settings.NotchVisible && base.Opacity > 0.01)
			{
				Rectangle screenBounds = Screen.PrimaryScreen?.Bounds ?? new Rectangle(0, 0, 1920, 1080);
				double screenLeftDip = (double)screenBounds.Left / dpi.DpiScaleX;
				double screenWidthDip = (double)screenBounds.Width / dpi.DpiScaleX;
				if (ShouldWakeFromTopEdge(cursorXDip, cursorYDip, screenLeftDip, screenWidthDip, Win32Interop.IsLeftMouseButtonDown()))
				{
					_sm.Untuck(utcNow);
					SyncTargetShape();
				}
			}
			else if (ShouldAutoTuckOnCursorAway(_sm.CurrentSurface, _settings.NotchAutoHide, InlineReplyBox.IsFocused || CommandBarBox.IsFocused, cursorXDip, cursorYDip, base.Left, _rectMainPill, _rectSplitPill))
			{
				_botHovered = false;
				_sm.Tuck();
				SyncTargetShape();
			}
			double num = (base.Left + base.Width / 2.0) * dpi.DpiScaleX;
			double num2 = (base.Top + 24.0) * dpi.DpiScaleY;
			_botLookX = Math.Clamp((float)(((double)lpPoint.X - num) / 280.0), -1f, 1f);
			_botLookY = Math.Clamp((float)(((double)lpPoint.Y - num2) / 240.0), -1f, 1f);
		}
		if (runSlowChecks)
		{
			Canvas.InvalidateVisual();
		}
	}

	private void OnFrameRendering(object? sender, EventArgs e)
	{
		float value = (float)_frameClock.Elapsed.TotalSeconds;
		_frameClock.Restart();
		value = Math.Clamp(value, 0.001f, 0.05f);
		_pulsePhase += value * 3.2f;
		_botAnimTime += value;
		bool flag = _geom.Step(value, (float)_settings.SpringSpeed);
		IslandSurface currentSurface = _sm.CurrentSurface;
		bool flag2 = (((uint)currentSurface <= 3u || currentSurface == IslandSurface.DeviceAlert) ? true : false);
		bool flag3 = false;
		if (flag2 && (double)_botAnimTime - _lastBotFrameTime >= 0.032)
		{
			_lastBotFrameTime = _botAnimTime;
			flag3 = true;
		}
		if (flag || flag3 || _media.Current.IsPlaying || _sm.ActiveNotification != null || _pendingApproval != null || _agentPipe.CurrentActivity.IsActive)
		{
			Canvas.InvalidateVisual();
		}
	}

	private void OnPaintSurface(object? sender, SKPaintSurfaceEventArgs e)
	{
		RenderFrame(e.Surface.Canvas, e.Info.Width, e.Info.Height);
	}

	internal void OpenTrayForTest(bool showApps)
	{
		_trayShowIcons = showApps;
		_trayNotifPage = 0;
		_sm.OpenPanel(6);
		IslandShape islandShape = _sm.ComputeShape(_settings);
		_geom.SetTarget(islandShape.Width, islandShape.Height, islandShape.Radius, NotchSpring.Expand, immediate: true);
		if (!showApps)
		{
			return;
		}
		_trayPanel.CaptureAsync();
		for (int i = 0; i < 40; i++)
		{
			if (!_trayPanel.IsCapturing)
			{
				break;
			}
			Thread.Sleep(50);
		}
	}

	internal bool ClickFirstTrayNotifForTest()
	{
		if (_trayNotifRects.Count == 0)
		{
			return false;
		}
		NotificationItem item = _trayNotifRects[0].item;
		_sm.PushNotification(item, DateTime.UtcNow);
		SyncTargetShape();
		return true;
	}

	internal void OpenMediaPillForTest()
	{
		_sm.SetMediaActive(active: true);
		IslandShape islandShape = _sm.ComputeShape(_settings);
		_geom.SetTarget(islandShape.Width, islandShape.Height, islandShape.Radius, NotchSpring.Appear, immediate: true);
	}

	internal void OpenTuckedForTest()
	{
		_sm.Tuck();
		IslandShape islandShape = _sm.ComputeShape(_settings);
		_geom.SetTarget(islandShape.Width, islandShape.Height, islandShape.Radius, NotchSpring.Dismiss, immediate: true);
	}

	internal void OpenShelfForTest(bool showClipboard)
	{
		_shelfShowClipboard = showClipboard;
		_sm.OpenPanel(4);
		IslandShape islandShape = _sm.ComputeShape(_settings);
		_geom.SetTarget(islandShape.Width, islandShape.Height, islandShape.Radius, NotchSpring.Expand, immediate: true);
	}

	internal void OpenPanelForTest(int mode)
	{
		_sm.OpenPanel(mode);
		IslandShape islandShape = _sm.ComputeShape(_settings);
		_geom.SetTarget(islandShape.Width, islandShape.Height, islandShape.Radius, NotchSpring.Expand, immediate: true);
	}

	internal void OpenHudForTest(HudEvent ev)
	{
		_sm.PushHud(ev, DateTime.UtcNow);
		IslandShape islandShape = _sm.ComputeShape(_settings);
		_geom.SetTarget(islandShape.Width, islandShape.Height, islandShape.Radius, NotchSpring.Expand, immediate: true);
	}

	internal void OpenDeviceAlertForTest(DeviceAlertEvent ev)
	{
		_sm.PushDeviceAlert(ev, DateTime.UtcNow);
		IslandShape islandShape = _sm.ComputeShape(_settings);
		_geom.SetTarget(islandShape.Width, islandShape.Height, islandShape.Radius, NotchSpring.Alert, immediate: true);
	}

	internal void OpenCommandBarForTest(string query)
	{
		_sm.OpenCommandBar();
		_commandSelectedIndex = 0;
		RefreshCommandResults(query);
		IslandShape islandShape = _sm.ComputeShape(_settings);
		_geom.SetTarget(islandShape.Width, islandShape.Height, islandShape.Radius, NotchSpring.Expand, immediate: true);
	}

	internal void RenderToPngForTest(string filePath, int width = 520, int height = 310)
	{
		using SKSurface sKSurface = SKSurface.Create(new SKImageInfo(width, height, SKColorType.Bgra8888, SKAlphaType.Premul));
		RenderFrame(sKSurface.Canvas, width, height);
		using SKImage sKImage = sKSurface.Snapshot();
		using SKData sKData = sKImage.Encode(SKEncodedImageFormat.Png, 100);
		Directory.CreateDirectory(Path.GetDirectoryName(filePath));
		using FileStream target = File.OpenWrite(filePath);
		sKData.SaveTo(target);
	}

	private void RenderFrame(SKCanvas canvas, int infoWidth, int infoHeight)
	{
		canvas.Clear(SKColors.Transparent);
		ThemePalette palette = _settings.GetPalette();
		float num = (float)infoWidth / 2f;
		float width = _geom.Width;
		float height = _geom.Height;
		float radius = _geom.Radius;
		float openProgress = Math.Clamp((height - 3f) / 28f, 0f, 1f);
		float num2 = ((_settings.NotchStyle == NotchPlacementStyle.Attached) ? 0f : (12f * openProgress));
		IslandShape islandShape = _sm.ComputeShape(_settings);
		float num3 = (islandShape.ShowSplitPill ? 24f : 0f);
		SKRect sKRect = (_rectMainPill = new SKRect(num - width / 2f - num3, num2, num + width / 2f - num3, num2 + height));
		DrawIslandBody(canvas, sKRect, radius, palette);
		_rectSplitPill = SKRect.Empty;
		if (islandShape.ShowSplitPill)
		{
			float num4 = MathF.Min(height, 40f);
			SKRect rect = (_rectSplitPill = new SKRect(sKRect.Right + 10f, sKRect.Top + (height - num4) / 2f, sKRect.Right + 10f + num4, sKRect.Top + (height + num4) / 2f));
			DrawIslandBody(canvas, rect, num4 / 2f, palette);
			DrawSplitMiniContent(canvas, rect, palette);
		}
		canvas.Save();
		canvas.ClipRoundRect(new SKRoundRect(sKRect, radius, radius), SKClipOperation.Intersect, antialias: true);
		_quickChipRects.Clear();
		_shelfItemRects.Clear();
		_panelTabRects.Clear();
		_trayTileRects.Clear();
		_trayNotifRects.Clear();
		_todoRowRects.Clear();
		_commandResultRects.Clear();
		_shelfQrBtnRects.Clear();
		_clipPinBtnRects.Clear();
		_rectCloseBtn = SKRect.Empty;
		_rectPanelCloseBtn = SKRect.Empty;
		_rectMediaSeekBar = SKRect.Empty;
		_rectWellnessDone = SKRect.Empty;
		_rectWellnessSnooze = SKRect.Empty;
		_rectShelfPickFile = SKRect.Empty;
		_rectShelfCloseQr = SKRect.Empty;
		_rectShelfCopyQrUrl = SKRect.Empty;
		_rectCtrlMicBtn = SKRect.Empty;
		IslandSurface currentSurface = _sm.CurrentSurface;
		bool flag = (uint)(currentSurface - 10) <= 5u;
		SKRect rect2 = (flag ? new SKRect(sKRect.Left, sKRect.Top + 34f, sKRect.Right, sKRect.Bottom) : sKRect);
		if (flag)
		{
			DrawPanelTabBar(canvas, sKRect, palette);
		}
		switch (_sm.CurrentSurface)
		{
		case IslandSurface.Tucked:
			DrawTuckedStrip(canvas, sKRect, palette);
			break;
		case IslandSurface.SystemHud:
			DrawSystemHud(canvas, sKRect, palette);
			break;
		case IslandSurface.DeviceAlert:
			DrawDeviceAlert(canvas, sKRect, palette);
			break;
		case IslandSurface.CommandBar:
			DrawCommandBar(canvas, sKRect, palette);
			break;
		case IslandSurface.AgentApproval:
			DrawAgentApprovalCard(canvas, sKRect, palette);
			break;
		case IslandSurface.AgentPill:
			DrawAgentPill(canvas, sKRect, palette);
			break;
		case IslandSurface.NotifExpanded:
			DrawNotifExpanded(canvas, sKRect, palette);
			break;
		case IslandSurface.NotifCompact:
			DrawNotifCompact(canvas, sKRect, palette);
			break;
		case IslandSurface.MediaPill:
			DrawMediaPill(canvas, sKRect, palette);
			break;
		case IslandSurface.MediaPanel:
			DrawMediaPanel(canvas, rect2, palette);
			break;
		case IslandSurface.HardwarePanel:
			DrawHardwarePanel(canvas, rect2, palette);
			break;
		case IslandSurface.FocusTimerPanel:
			DrawFocusTimerPanel(canvas, rect2, palette);
			break;
		case IslandSurface.ShelfPanel:
			DrawShelfPanel(canvas, rect2, palette);
			break;
		case IslandSurface.CalendarPanel:
			DrawCalendarPanel(canvas, rect2, palette);
			break;
		case IslandSurface.TrayPanel:
			DrawTrayPanel(canvas, rect2, palette);
			break;
		default:
			DrawIdlePill(canvas, sKRect, palette);
			break;
		}
		canvas.Restore();
	}

	private void DrawIslandBody(SKCanvas canvas, SKRect rect, float radius, ThemePalette p)
	{
		SKRoundRect rect2 = new SKRoundRect(rect, radius, radius);
		if (rect.Height <= 5.5f)
		{
			using SKPaint slimBg = new SKPaint
			{
				Color = ParseColor(p.SurfaceHex, (byte)165),
				IsAntialias = true
			};
			canvas.DrawRoundRect(rect2, slimBg);
			return;
		}
		using SKPaint paint = new SKPaint
		{
			Color = ParseColor(p.SurfaceHex, (byte)246),
			IsAntialias = true,
			ImageFilter = SKImageFilter.CreateDropShadow(0f, 8f, 14f, 14f, new SKColor(0, 0, 0, 138))
		};
		canvas.DrawRoundRect(rect2, paint);
		SKPaint sKPaint = new SKPaint();
		sKPaint.IsAntialias = true;
		sKPaint.Shader = SKShader.CreateLinearGradient(new SKPoint(rect.Left, rect.Top), new SKPoint(rect.Left, rect.Bottom), new SKColor[3]
		{
			new SKColor(byte.MaxValue, byte.MaxValue, byte.MaxValue, 32),
			new SKColor(byte.MaxValue, byte.MaxValue, byte.MaxValue, 8),
			SKColors.Transparent
		}, new float[3] { 0f, 0.38f, 1f }, SKShaderTileMode.Clamp);
		using SKPaint paint2 = sKPaint;
		canvas.DrawRoundRect(rect2, paint2);
		SKColor sKColor = (_privacy.IsCamActive ? new SKColor(34, 197, 94) : ((_privacy.IsMicActive && !_privacy.IsMicMuted) ? new SKColor(245, 158, 11) : ParseColor(p.AccentHex)));
		bool flag = _privacy.IsCamActive || (_privacy.IsMicActive && !_privacy.IsMicMuted) || _media.Current.IsPlaying || _sm.CurrentSurface == IslandSurface.DeviceAlert;
		sKPaint = new SKPaint();
		sKPaint.IsAntialias = true;
		sKPaint.Style = SKPaintStyle.Stroke;
		sKPaint.StrokeWidth = (flag ? 1.25f : 1f);
		sKPaint.Shader = SKShader.CreateLinearGradient(new SKPoint(rect.Left, rect.Top), new SKPoint(rect.Right, rect.Bottom), new SKColor[3]
		{
			sKColor.WithAlpha((byte)(flag ? 135 : 75)),
			ParseColor(p.BorderHex),
			sKColor.WithAlpha((byte)(flag ? 90 : 45))
		}, new float[3] { 0f, 0.5f, 1f }, SKShaderTileMode.Clamp);
		using SKPaint paint3 = sKPaint;
		canvas.DrawRoundRect(rect2, paint3);
	}

	private void DrawSplitMiniContent(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		SKColor color = ParseColor(p.AccentHex);
		float midX = rect.MidX;
		float midY = rect.MidY;
		float[] bands = _fft.GetBands();
		for (int i = 0; i < 4; i++)
		{
			float num = 4f + MathF.Max(bands[i * 2], 0.18f + 0.15f * MathF.Sin(_pulsePhase + (float)i)) * 12f;
			float num2 = midX - 9f + (float)i * 5f;
			using SKPaint paint = new SKPaint
			{
				Color = color,
				IsAntialias = true
			};
			canvas.DrawRoundRect(new SKRect(num2, midY - num / 2f, num2 + 3f, midY + num / 2f), 1.5f, 1.5f, paint);
		}
	}

	private void DrawPanelTabBar(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		SKColor color = ParseColor(p.AccentHex);
		SKColor sKColor = ParseColor(p.TextHex);
		SKColor sKColor2 = ParseColor(p.MutedHex);
		int num = _sm.CurrentSurface switch
		{
			IslandSurface.MediaPanel => 1, 
			IslandSurface.HardwarePanel => 2, 
			IslandSurface.FocusTimerPanel => 3, 
			IslandSurface.ShelfPanel => 4, 
			IslandSurface.CalendarPanel => 5, 
			IslandSurface.TrayPanel => 6, 
			_ => 0, 
		};
		(int, string, float)[] array = new(int, string, float)[6]
		{
			(1, "Media", 52f),
			(2, "Sistem", 54f),
			(3, "Fokus", 50f),
			(4, "Shelf", 48f),
			(5, "Kalender", 66f),
			(6, "Tray", 46f)
		};
		float num2 = rect.Left + 14f;
		float num3 = rect.Top + 10f;
		float num4 = 24f;
		using SKPaint sKPaint = new SKPaint
		{
			Color = color.WithAlpha(48),
			IsAntialias = true
		};
		using SKPaint paint = new SKPaint
		{
			Color = color.WithAlpha(130),
			Style = SKPaintStyle.Stroke,
			StrokeWidth = 1f,
			IsAntialias = true
		};
		using SKPaint sKPaint2 = new SKPaint
		{
			Color = new SKColor(byte.MaxValue, byte.MaxValue, byte.MaxValue, 14),
			IsAntialias = true
		};
		(int, string, float)[] array2 = array;
		for (int i = 0; i < array2.Length; i++)
		{
			(int, string, float) tuple = array2[i];
			int item = tuple.Item1;
			string item2 = tuple.Item2;
			float item3 = tuple.Item3;
			SKRect sKRect = new SKRect(num2, num3, num2 + item3, num3 + num4);
			bool flag = item == num;
			canvas.DrawRoundRect(sKRect, 12f, 12f, flag ? sKPaint : sKPaint2);
			if (flag)
			{
				canvas.DrawRoundRect(sKRect, 12f, 12f, paint);
				using SKPaint paint2 = new SKPaint
				{
					Color = color,
					IsAntialias = true
				};
				canvas.DrawRoundRect(new SKRect(sKRect.MidX - 10f, sKRect.Bottom - 2.5f, sKRect.MidX + 10f, sKRect.Bottom - 0.5f), 1f, 1f, paint2);
			}
			DrawCenteredText(canvas, item2, sKRect, 10.5f, flag ? sKColor : sKColor2, flag);
			_panelTabRects.Add((sKRect, item));
			num2 += item3 + 5f;
		}
		SKColor color2 = (_privacy.IsCamActive ? new SKColor(34, 197, 94) : ((_privacy.IsMicActive && !_privacy.IsMicMuted) ? new SKColor(245, 158, 11) : (_privacy.IsMicMuted ? ParseColor(p.WarnHex) : ParseColor(p.LiveHex))));
		using (SKPaint paint3 = new SKPaint
		{
			Color = color2,
			IsAntialias = true
		})
		{
			canvas.DrawCircle(rect.Right - 46f, num3 + num4 / 2f, 3.5f, paint3);
		}
		_rectPanelCloseBtn = new SKRect(rect.Right - 36f, num3, rect.Right - 14f, num3 + num4);
		canvas.DrawRoundRect(_rectPanelCloseBtn, 11f, 11f, sKPaint2);
		DrawText(canvas, "×", _rectPanelCloseBtn.MidX - 4f, _rectPanelCloseBtn.MidY + 4.5f, 13f, sKColor2, bold: true);
		using SKPaint paint4 = new SKPaint
		{
			Color = new SKColor(byte.MaxValue, byte.MaxValue, byte.MaxValue, 18)
		};
		canvas.DrawRect(rect.Left + 16f, num3 + num4 + 5f, rect.Width - 32f, 1f, paint4);
	}

	private void DrawTuckedStrip(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		bool isCamActive = _privacy.IsCamActive;
		bool flag = _privacy.IsMicActive && !_privacy.IsMicMuted;
		bool flag2 = _media.Current.IsPlaying || _focusRunning;
		int num = (isCamActive ? 1 : 0) + (flag ? 1 : 0) + (flag2 ? 1 : 0);
		float barHalf = MathF.Min(1.25f, rect.Height * 0.42f);
		float dotR = MathF.Min(1.4f, rect.Height * 0.46f);
		using SKPaint paint = new SKPaint
		{
			Color = ParseColor(p.AccentHex, (byte)215),
			IsAntialias = true
		};
		if (num == 0)
		{
			float left = rect.Left + 8f;
			float right = rect.Right - 8f;
			canvas.DrawRoundRect(new SKRect(left, rect.MidY - barHalf, right, rect.MidY + barHalf), barHalf, barHalf, paint);
			return;
		}
		float num2 = rect.Left + 8f;
		float y = rect.Right - 8f - (float)num * 6.5f;
		canvas.DrawRoundRect(new SKRect(num2, rect.MidY - barHalf, MathF.Max(num2 + 16f, y), rect.MidY + barHalf), barHalf, barHalf, paint);
		float num3 = rect.Right - 7f;
		if (isCamActive)
		{
			using SKPaint paint3 = new SKPaint
			{
				Color = new SKColor(34, 197, 94),
				IsAntialias = true
			};
			canvas.DrawCircle(num3, rect.MidY, dotR, paint3);
			num3 -= 6f;
		}
		if (flag)
		{
			using SKPaint paint4 = new SKPaint
			{
				Color = new SKColor(245, 158, 11),
				IsAntialias = true
			};
			canvas.DrawCircle(num3, rect.MidY, dotR, paint4);
			num3 -= 6f;
		}
		if (flag2)
		{
			using (SKPaint paint5 = new SKPaint
			{
				Color = ParseColor(p.AccentHex),
				IsAntialias = true
			})
			{
				canvas.DrawCircle(num3, rect.MidY, dotR, paint5);
				return;
			}
		}
	}

	private void DrawIdlePill(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		SKColor sKColor = ParseColor(p.AccentHex);
		SKColor color = ParseColor(p.TextHex);
		SKColor color2 = ParseColor(p.MutedHex);
		bool flag = _settings.BotOnlyIdle && _sm.CurrentSurface == IslandSurface.Idle;
		float cx = (flag ? rect.MidX : (rect.Left + 24f));
		DrawMascotBot(canvas, cx, rect.MidY + (flag ? 2.5f : 3f), flag ? 1.02f : 0.9f, sKColor);
		if (flag)
		{
			return;
		}
		DrawText(canvas, _hardware.Current.ClockText, rect.Left + 47f, rect.MidY + 4.5f, 12.5f, color, bold: true);
		using SKPaint paint = new SKPaint
		{
			Color = new SKColor(byte.MaxValue, byte.MaxValue, byte.MaxValue, 34)
		};
		canvas.DrawRect(rect.Left + 92f, rect.MidY - 7f, 1f, 14f, paint);
		float[] bands = _fft.GetBands();
		for (int i = 0; i < 5; i++)
		{
			float num = (_fft.IsRunning ? bands[i * 2] : 0f);
			float num2 = 4f + MathF.Max(num * 14f, 2f + 2f * MathF.Sin(_pulsePhase + (float)i * 0.7f));
			float num3 = rect.Left + 104f + (float)i * 5f;
			using SKPaint paint2 = new SKPaint
			{
				Color = ((i % 2 == 0) ? sKColor : ParseColor(p.LiveHex)),
				IsAntialias = true
			};
			canvas.DrawRoundRect(new SKRect(num3, rect.MidY - num2 / 2f, num3 + 3f, rect.MidY + num2 / 2f), 1.5f, 1.5f, paint2);
		}
		string text = $"{(_hardware.Current.WifiOnline ? "Wi-Fi" : "Off")} · {_hardware.Current.BatteryPercent}%";
		DrawText(canvas, text, rect.Left + 144f, rect.MidY + 4f, 11f, color2);
		using SKPaint paint3 = new SKPaint
		{
			Color = ParseColor(p.LiveHex),
			IsAntialias = true
		};
		canvas.DrawCircle(rect.Right - 14f, rect.MidY, 3.5f, paint3);
	}

	private void DrawMascotBot(SKCanvas canvas, float cx, float cy, float scale, SKColor accent)
	{
		if (_settings.BotMascot == BotMascotStyle.ClassicFluent)
		{
			DrawFluentBot(canvas, cx, cy - 2f, accent);
			return;
		}
		float[] bands = _fft.GetBands();
		float audioEnergy = ((_fft.IsRunning && _media.Current.IsPlaying) ? ((bands[0] + bands[1] + bands[2]) / 3f) : 0f);
		BotMascotStyle resolvedCharacter = PastelBotRenderer.ResolveCharacter(_settings.BotMascot, _media.Current.IsPlaying, _agentPipe.CurrentActivity.IsActive, _focusRunning, _botAnimTime);
		bool flag = _botHovered || DateTime.UtcNow < _botHappyUntil;
		bool isSleeping = _settings.LivingBotEnabled && _botCompanion.IsSleeping;
		bool flag2 = _settings.LivingBotEnabled && _botCompanion.IsCelebrating();
		bool isWaving = flag || (_settings.LivingBotEnabled && (_botCompanion.IsWakeWaving() || flag2));
		BotRenderState state = new BotRenderState(resolvedCharacter, _botAnimTime, _botLookX, _botLookY, audioEnergy, flag, isWaving, _media.Current.IsPlaying, isSleeping, flag2);
		PastelBotRenderer.Draw(canvas, cx, cy, scale, state);
	}

	private void DrawFluentBot(SKCanvas canvas, float cx, float cy, SKColor accent)
	{
		using SKPaint paint = new SKPaint
		{
			Color = accent,
			IsAntialias = true
		};
		canvas.DrawCircle(cx + _botLookX * 1.2f, cy - 10f, 2f, paint);
		SKRect rect = new SKRect(cx - 10.5f, cy - 6.5f, cx + 10.5f, cy + 7.5f);
		using SKPaint paint2 = new SKPaint
		{
			Color = new SKColor(45, 53, 72),
			IsAntialias = true
		};
		using SKPaint paint3 = new SKPaint
		{
			Color = accent,
			Style = SKPaintStyle.Stroke,
			StrokeWidth = 1.3f,
			IsAntialias = true
		};
		canvas.DrawRoundRect(rect, 5.5f, 5.5f, paint2);
		canvas.DrawRoundRect(rect, 5.5f, 5.5f, paint3);
		float num = _botLookX * 2.2f;
		float num2 = _botLookY * 1.4f;
		canvas.DrawRoundRect(new SKRect(cx - 5.5f + num, cy - 2f + num2, cx - 2.5f + num, cy + 2.2f + num2), 1.5f, 1.5f, paint);
		canvas.DrawRoundRect(new SKRect(cx + 2.5f + num, cy - 2f + num2, cx + 5.5f + num, cy + 2.2f + num2), 1.5f, 1.5f, paint);
	}

	private void DrawAgentPill(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		AgentActivityState currentActivity = _agentPipe.CurrentActivity;
		SKColor sKColor = ParseColor(p.LiveHex);
		DrawMascotBot(canvas, rect.Left + 22f, rect.MidY + 3f, 0.92f, sKColor);
		DrawText(canvas, currentActivity.AgentName + " · " + Truncate(currentActivity.Summary, 18), rect.Left + 44f, rect.MidY + 4.5f, 11.5f, ParseColor(p.TextHex), bold: true);
		int num = Math.Max(0, (int)(DateTime.UtcNow - currentActivity.StartedAt).TotalSeconds);
		DrawText(canvas, $"{num / 60}:{num % 60:00}", rect.Right - 42f, rect.MidY + 4.5f, 11f, sKColor, bold: true);
	}

	private void DrawAgentApprovalCard(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		AgentApprovalRequest pendingApproval = _pendingApproval;
		if (pendingApproval == null)
		{
			return;
		}
		SKColor color = ParseColor(p.LiveHex);
		SKColor color2 = ParseColor(p.WarnHex);
		SKColor color3 = ParseColor(p.TextHex);
		SKColor color4 = ParseColor(p.MutedHex);
		SKRect rect2 = new SKRect(rect.Left + 18f, rect.Top + 16f, rect.Left + 50f, rect.Top + 48f);
		using SKPaint paint = new SKPaint
		{
			Color = color.WithAlpha(40),
			IsAntialias = true
		};
		using SKPaint paint2 = new SKPaint
		{
			Color = color,
			Style = SKPaintStyle.Stroke,
			StrokeWidth = 1f,
			IsAntialias = true
		};
		canvas.DrawRoundRect(rect2, 10f, 10f, paint);
		canvas.DrawRoundRect(rect2, 10f, 10f, paint2);
		DrawText(canvas, "AI", rect2.Left + 9f, rect2.MidY + 5f, 12f, color, bold: true);
		DrawText(canvas, "Permission Request · " + pendingApproval.AgentName, rect.Left + 60f, rect.Top + 28f, 13f, color3, bold: true);
		DrawText(canvas, "Tool: " + pendingApproval.ToolName + " · Named Pipe", rect.Left + 60f, rect.Top + 45f, 10.5f, color4);
		int value = Math.Max(0, pendingApproval.TimeoutSeconds - (int)(DateTime.UtcNow - pendingApproval.CreatedAt).TotalSeconds);
		SKRect rect3 = new SKRect(rect.Right - 64f, rect.Top + 16f, rect.Right - 18f, rect.Top + 38f);
		using SKPaint paint3 = new SKPaint
		{
			Color = color2.WithAlpha(36),
			IsAntialias = true
		};
		canvas.DrawRoundRect(rect3, 11f, 11f, paint3);
		DrawText(canvas, $"{value}s", rect3.Left + 11f, rect3.MidY + 4f, 10.5f, color2, bold: true);
		SKRect rect4 = new SKRect(rect.Left + 18f, rect.Top + 58f, rect.Right - 18f, rect.Top + 122f);
		using SKPaint paint4 = new SKPaint
		{
			Color = ParseColor(p.InputHex),
			IsAntialias = true
		};
		canvas.DrawRoundRect(rect4, 10f, 10f, paint4);
		DrawText(canvas, "$ " + Truncate(pendingApproval.CommandPreview, 52), rect4.Left + 12f, rect4.Top + 26f, 11.5f, ParseColor(p.AccentHex), bold: true);
		DrawText(canvas, Truncate(pendingApproval.WorkingDirectory, 58), rect4.Left + 12f, rect4.Top + 48f, 10f, color4);
		float num = rect.Bottom - 48f;
		_rectApproveDeny = new SKRect(rect.Left + 18f, num, rect.Left + 138f, num + 34f);
		_rectApproveAlways = new SKRect(rect.Left + 150f, num, rect.Left + 294f, num + 34f);
		_rectApproveAllow = new SKRect(rect.Left + 306f, num, rect.Right - 18f, num + 34f);
		using SKPaint paint5 = new SKPaint
		{
			Color = new SKColor(239, 68, 68, 42),
			IsAntialias = true
		};
		using SKPaint paint6 = new SKPaint
		{
			Color = ParseColor(p.CardHex),
			IsAntialias = true
		};
		using SKPaint paint7 = new SKPaint
		{
			Color = color,
			IsAntialias = true
		};
		canvas.DrawRoundRect(_rectApproveDeny, 17f, 17f, paint5);
		canvas.DrawRoundRect(_rectApproveAlways, 17f, 17f, paint6);
		canvas.DrawRoundRect(_rectApproveAllow, 17f, 17f, paint7);
		DrawText(canvas, "Tolak", _rectApproveDeny.Left + 44f, _rectApproveDeny.MidY + 4.5f, 11.5f, new SKColor(252, 165, 165), bold: true);
		DrawText(canvas, "Selalu (Sesi)", _rectApproveAlways.Left + 34f, _rectApproveAlways.MidY + 4.5f, 11.5f, color3, bold: true);
		DrawText(canvas, "Izinkan", _rectApproveAllow.Left + 48f, _rectApproveAllow.MidY + 4.5f, 11.5f, new SKColor(5, 46, 22), bold: true);
	}

	private void DrawNotifExpanded(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		NotificationItem activeNotification = _sm.ActiveNotification;
		if (activeNotification == null)
		{
			return;
		}
		SKColor sKColor = ParseColor(activeNotification.AccentHex);
		SKColor color = ParseColor(p.TextHex);
		SKColor color2 = ParseColor(p.MutedHex);
		SKRect rect2 = new SKRect(rect.Left + 18f, rect.Top + 16f, rect.Left + 54f, rect.Top + 52f);
		SKPaint sKPaint = new SKPaint();
		sKPaint.IsAntialias = true;
		sKPaint.Shader = SKShader.CreateLinearGradient(new SKPoint(rect2.Left, rect2.Top), new SKPoint(rect2.Right, rect2.Bottom), new SKColor[2]
		{
			sKColor,
			new SKColor(37, 99, 235)
		}, SKShaderTileMode.Clamp);
		using SKPaint paint = sKPaint;
		canvas.DrawRoundRect(rect2, 18f, 18f, paint);
		string text = (string.IsNullOrEmpty(activeNotification.Sender) ? "N" : activeNotification.Sender.Substring(0, 1).ToUpperInvariant());
		DrawText(canvas, text, rect2.MidX - 5f, rect2.MidY + 5.5f, 15f, SKColors.White, bold: true);
		using SKPaint paint2 = new SKPaint
		{
			Color = ParseColor(p.SurfaceHex),
			IsAntialias = true
		};
		using SKPaint paint3 = new SKPaint
		{
			Color = ParseColor(p.LiveHex),
			IsAntialias = true
		};
		canvas.DrawCircle(rect2.Right - 2f, rect2.Bottom - 2f, 6f, paint2);
		canvas.DrawCircle(rect2.Right - 2f, rect2.Bottom - 2f, 4.2f, paint3);
		DrawText(canvas, activeNotification.Sender, rect.Left + 66f, rect.Top + 28f, 13.5f, color, bold: true);
		string text2 = ((activeNotification.ChatId != 0L) ? "Telegram TDLib · baru saja" : (activeNotification.AppName + " · baru saja"));
		DrawText(canvas, text2, rect.Left + 66f, rect.Top + 45f, 10.5f, color2);
		_rectCloseBtn = new SKRect(rect.Right - 34f, rect.Top + 12f, rect.Right - 12f, rect.Top + 34f);
		DrawText(canvas, "×", _rectCloseBtn.MidX - 4f, _rectCloseBtn.MidY + 5f, 15f, color2);
		SKRect rect3 = new SKRect(rect.Left + 66f, rect.Top + 54f, rect.Right - 18f, rect.Top + 90f);
		using SKPaint paint4 = new SKPaint
		{
			Color = ParseColor(p.CardHex),
			IsAntialias = true
		};
		canvas.DrawRoundRect(rect3, 10f, 10f, paint4);
		DrawText(canvas, Truncate(activeNotification.Message, 54), rect3.Left + 12f, rect3.MidY + 4.5f, 12f, color);
		if (activeNotification.IsChat)
		{
			string[] source = new string[3] { "Otw", "Gas!", "Bentar 5m" };
			float num = rect.Right - 40f;
			foreach (string item in source.Reverse())
			{
				float num2 = (float)item.Length * 7.2f + 18f;
				num -= num2;
				SKRect sKRect = new SKRect(num, rect.Top + 18f, num + num2, rect.Top + 38f);
				using SKPaint paint5 = new SKPaint
				{
					Color = ParseColor(p.CardHex),
					IsAntialias = true
				};
				canvas.DrawRoundRect(sKRect, 10f, 10f, paint5);
				DrawText(canvas, item, sKRect.Left + 9f, sKRect.MidY + 3.5f, 10f, color);
				_quickChipRects.Add((sKRect, item));
				num -= 6f;
			}
		}
		float y = (rect.Width - 40f) * (float)_sm.NotificationProgress;
		using SKPaint paint6 = new SKPaint
		{
			Color = sKColor,
			IsAntialias = true
		};
		canvas.DrawRoundRect(new SKRect(rect.Left + 20f, rect.Bottom - 4f, rect.Left + 20f + MathF.Max(4f, y), rect.Bottom - 1.5f), 1.5f, 1.5f, paint6);
	}

	private void DrawNotifCompact(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		NotificationItem activeNotification = _sm.ActiveNotification;
		if (activeNotification == null)
		{
			return;
		}
		SKColor color = ParseColor(activeNotification.AccentHex);
		SKRect rect2 = new SKRect(rect.Left + 9f, rect.MidY - 12f, rect.Left + 33f, rect.MidY + 12f);
		using SKPaint paint = new SKPaint
		{
			Color = color,
			IsAntialias = true
		};
		canvas.DrawRoundRect(rect2, 12f, 12f, paint);
		string text = (string.IsNullOrEmpty(activeNotification.Sender) ? "N" : activeNotification.Sender.Substring(0, 1).ToUpperInvariant());
		DrawText(canvas, text, rect2.MidX - 4f, rect2.MidY + 4.5f, 11.5f, SKColors.White, bold: true);
		DrawText(canvas, Truncate(activeNotification.Sender, 16), rect.Left + 42f, rect.Top + 16f, 11f, ParseColor(p.TextHex), bold: true);
		DrawText(canvas, Truncate(activeNotification.Message, 32), rect.Left + 42f, rect.Top + 31f, 10f, ParseColor(p.MutedHex));
		_rectCloseBtn = new SKRect(rect.Right - 28f, rect.MidY - 10f, rect.Right - 8f, rect.MidY + 10f);
		DrawText(canvas, "×", _rectCloseBtn.MidX - 3.5f, _rectCloseBtn.MidY + 4f, 13f, ParseColor(p.MutedHex));
		float y = (rect.Width - 36f) * (float)_sm.NotificationProgress;
		using SKPaint paint2 = new SKPaint
		{
			Color = color,
			IsAntialias = true
		};
		canvas.DrawRect(rect.Left + 18f, rect.Bottom - 2.5f, MathF.Max(2f, y), 2.5f, paint2);
	}

	private void DrawMediaPill(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		MediaSnapshot current = _media.Current;
		SKColor sKColor = ParseColor(p.AccentHex);
		SKColor color = ParseColor(p.TextHex);
		SKColor color2 = ParseColor(p.MutedHex);
		DrawMascotBot(canvas, rect.Left + 21f, rect.MidY + 3f, 0.92f, sKColor);
		SKRect rect2 = new SKRect(rect.Left + 38f, rect.MidY - 12f, rect.Left + 62f, rect.MidY + 12f);
		DrawAlbumArt(canvas, rect2, 6.5f, sKColor);
		DrawText(canvas, Truncate(current.Title, 26), rect.Left + 70f, rect.Top + 16.5f, 11f, color, bold: true);
		DrawText(canvas, Truncate(current.Artist + " · " + current.SourceApp, 30), rect.Left + 70f, rect.Top + 30.5f, 9.2f, color2);
		using SKPaint paint = new SKPaint
		{
			Color = new SKColor(byte.MaxValue, byte.MaxValue, byte.MaxValue, 28)
		};
		canvas.DrawRect(rect.Right - 118f, rect.MidY - 8f, 1f, 16f, paint);
		HardwareSnapshot current2 = _hardware.Current;
		DrawText(canvas, current2.ClockText, rect.Right - 110f, rect.Top + 16.5f, 11f, color, bold: true);
		DrawText(canvas, $"{(current2.WifiOnline ? "Wi-Fi" : "Off")} · {current2.BatteryPercent}%", rect.Right - 110f, rect.Top + 30.5f, 8.8f, color2);
		float[] bands = _fft.GetBands();
		for (int i = 0; i < 6; i++)
		{
			float num = ((_fft.IsRunning && current.IsPlaying) ? bands[i] : (0.22f + 0.3f * MathF.Abs(MathF.Sin(_pulsePhase + (float)i * 0.6f))));
			float num2 = 4f + num * 18f;
			float num3 = rect.Right - 42f + (float)i * 5f;
			using SKPaint paint2 = new SKPaint
			{
				Color = ((i % 3 == 0) ? ParseColor(p.LiveHex) : sKColor),
				IsAntialias = true
			};
			canvas.DrawRoundRect(new SKRect(num3, rect.MidY - num2 / 2f, num3 + 3f, rect.MidY + num2 / 2f), 1.5f, 1.5f, paint2);
		}
	}

	private void DrawMediaPanel(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		MediaSnapshot current = _media.Current;
		SKColor sKColor = ParseColor(p.AccentHex);
		SKColor color = ParseColor(p.TextHex);
		SKColor color2 = ParseColor(p.MutedHex);
		SKRect rect2 = new SKRect(rect.Left + 20f, rect.Top + 18f, rect.Left + 84f, rect.Top + 82f);
		DrawAlbumArt(canvas, rect2, 14f, sKColor);
		string s = (string.IsNullOrWhiteSpace(current.Title) ? "Tidak ada media aktif" : current.Title);
		string s2 = (string.IsNullOrWhiteSpace(current.Artist) ? "Putar musik di Spotify / Browser" : (current.Artist + " · " + current.SourceApp));
		DrawText(canvas, Truncate(s, 34), rect.Left + 98f, rect.Top + 34f, 13.5f, color, bold: true);
		DrawText(canvas, Truncate(s2, 40), rect.Left + 98f, rect.Top + 52f, 11f, color2);
		TimeSpan livePosition = current.GetLivePosition();
		string text = (_settings.LyricsEnabled ? _lyrics.CurrentLineFor(livePosition) : "");
		if (!string.IsNullOrWhiteSpace(text))
		{
			DrawText(canvas, "♪ " + Truncate(text, 42), rect.Left + 98f, rect.Top + 72f, 11f, ParseColor(p.LiveHex), bold: true);
		}
		else
		{
			float[] bands = _fft.GetBands();
			for (int i = 0; i < 12; i++)
			{
				float num = ((_fft.IsRunning && current.IsPlaying) ? bands[i] : 0.12f);
				float num2 = 3f + num * 22f;
				float num3 = rect.Left + 98f + (float)i * 8f;
				using SKPaint paint = new SKPaint
				{
					Color = ((i % 3 == 0) ? ParseColor(p.LiveHex) : sKColor),
					IsAntialias = true
				};
				canvas.DrawRoundRect(new SKRect(num3, rect.Top + 82f - num2, num3 + 4.5f, rect.Top + 82f), 2f, 2f, paint);
			}
		}
		float num4 = ((current.Duration.TotalSeconds > 1.0) ? ((float)Math.Clamp(livePosition.TotalSeconds / current.Duration.TotalSeconds, 0.0, 1.0)) : 0f);
		SKRect rect3 = (_rectMediaSeekTrack = new SKRect(rect.Left + 20f, rect.Top + 100f, rect.Right - 20f, rect.Top + 105f));
		_rectMediaSeekBar = SKRect.Inflate(rect3, 0f, 9f);
		using SKPaint paint2 = new SKPaint
		{
			Color = new SKColor(byte.MaxValue, byte.MaxValue, byte.MaxValue, 36),
			IsAntialias = true
		};
		using SKPaint paint3 = new SKPaint
		{
			Color = sKColor,
			IsAntialias = true
		};
		canvas.DrawRoundRect(rect3, 2.5f, 2.5f, paint2);
		float num5 = rect3.Left + rect3.Width * num4;
		canvas.DrawRoundRect(new SKRect(rect3.Left, rect3.Top, num5, rect3.Bottom), 2.5f, 2.5f, paint3);
		if (current.Duration.TotalSeconds > 1.0)
		{
			using SKPaint paint4 = new SKPaint
			{
				Color = color,
				IsAntialias = true
			};
			canvas.DrawCircle(Math.Clamp(num5, rect3.Left + 3f, rect3.Right - 3f), rect3.MidY, 4.5f, paint4);
		}
		DrawText(canvas, livePosition.ToString("mm\\:ss"), rect3.Left, rect3.Bottom + 14f, 10f, color2);
		DrawText(canvas, current.Duration.ToString("mm\\:ss"), rect3.Right - 30f, rect3.Bottom + 14f, 10f, color2);
		float num6 = rect.Bottom - 30f;
		_rectPrevBtn = new SKRect(rect.MidX - 66f, num6 - 16f, rect.MidX - 34f, num6 + 16f);
		_rectPlayBtn = new SKRect(rect.MidX - 18f, num6 - 18f, rect.MidX + 18f, num6 + 18f);
		_rectNextBtn = new SKRect(rect.MidX + 34f, num6 - 16f, rect.MidX + 66f, num6 + 16f);
		using SKPaint paint5 = new SKPaint
		{
			Color = color,
			IsAntialias = true,
			Style = SKPaintStyle.Fill
		};
		canvas.DrawRect(_rectPrevBtn.MidX - 7f, num6 - 5.5f, 2.2f, 11f, paint5);
		using (SKPath sKPath = new SKPath())
		{
			sKPath.MoveTo(_rectPrevBtn.MidX - 3.5f, num6);
			sKPath.LineTo(_rectPrevBtn.MidX + 6f, num6 - 5.5f);
			sKPath.LineTo(_rectPrevBtn.MidX + 6f, num6 + 5.5f);
			sKPath.Close();
			canvas.DrawPath(sKPath, paint5);
		}
		using SKPaint paint6 = new SKPaint
		{
			Color = color,
			IsAntialias = true
		};
		canvas.DrawRoundRect(_rectPlayBtn, 18f, 18f, paint6);
		using SKPaint paint7 = new SKPaint
		{
			Color = ParseColor(p.SurfaceHex),
			IsAntialias = true,
			Style = SKPaintStyle.Fill
		};
		if (current.IsPlaying)
		{
			canvas.DrawRoundRect(new SKRect(_rectPlayBtn.MidX - 4.5f, num6 - 5.5f, _rectPlayBtn.MidX - 1.5f, num6 + 5.5f), 1f, 1f, paint7);
			canvas.DrawRoundRect(new SKRect(_rectPlayBtn.MidX + 1.5f, num6 - 5.5f, _rectPlayBtn.MidX + 4.5f, num6 + 5.5f), 1f, 1f, paint7);
		}
		else
		{
			using SKPath sKPath2 = new SKPath();
			sKPath2.MoveTo(_rectPlayBtn.MidX - 3.5f, num6 - 6f);
			sKPath2.LineTo(_rectPlayBtn.MidX + 6.5f, num6);
			sKPath2.LineTo(_rectPlayBtn.MidX - 3.5f, num6 + 6f);
			sKPath2.Close();
			canvas.DrawPath(sKPath2, paint7);
		}
		using (SKPath sKPath3 = new SKPath())
		{
			sKPath3.MoveTo(_rectNextBtn.MidX + 3.5f, num6);
			sKPath3.LineTo(_rectNextBtn.MidX - 6f, num6 - 5.5f);
			sKPath3.LineTo(_rectNextBtn.MidX - 6f, num6 + 5.5f);
			sKPath3.Close();
			canvas.DrawPath(sKPath3, paint5);
		}
		canvas.DrawRect(_rectNextBtn.MidX + 4.8f, num6 - 5.5f, 2.2f, 11f, paint5);
	}

	private void DrawHardwarePanel(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		HardwareSnapshot current = _hardware.Current;
		SKColor sKColor = ParseColor(p.TextHex);
		SKColor color = ParseColor(p.MutedHex);
		SKColor sKColor2 = ParseColor(p.AccentHex);
		SKColor sKColor3 = ParseColor(p.LiveHex);
		SKColor sKColor4 = ParseColor(p.CardHex);
		DrawText(canvas, "TELEMETRY & QUICK CONTROL CENTER", rect.Left + 18f, rect.Top + 20f, 10f, color, bold: true);
		float num = (rect.Width - 56f) / 3f;
		DrawMetricCard(canvas, new SKRect(rect.Left + 18f, rect.Top + 28f, rect.Left + 18f + num, rect.Top + 102f), "CPU", $"{current.CpuLoad:0}%", (current.CpuTemp > 0f) ? $"{current.CpuTemp:0}°C" : "Aktif", sKColor2, p);
		DrawMetricCard(canvas, new SKRect(rect.Left + 28f + num, rect.Top + 28f, rect.Left + 28f + num * 2f, rect.Top + 102f), "GPU", $"{current.GpuLoad:0}%", (current.GpuTemp > 0f) ? $"{current.GpuTemp:0}°C" : "Aktif", new SKColor(129, 140, 248), p);
		DrawMetricCard(canvas, new SKRect(rect.Left + 38f + num * 2f, rect.Top + 28f, rect.Right - 18f, rect.Top + 102f), "RAM", $"{current.RamUsedGb:0.0} GB", (current.RamTotalGb > 0f) ? $"/ {current.RamTotalGb:0} GB" : "Memory", sKColor3, p);
		using SKPaint paint = new SKPaint
		{
			Color = sKColor4,
			IsAntialias = true
		};
		using SKPaint paint2 = new SKPaint
		{
			Color = new SKColor(byte.MaxValue, byte.MaxValue, byte.MaxValue, 30),
			IsAntialias = true
		};
		using SKPaint paint3 = new SKPaint
		{
			Color = (_systemHud.IsMuted ? ParseColor(p.WarnHex) : sKColor2),
			IsAntialias = true
		};
		using SKPaint paint4 = new SKPaint
		{
			Color = new SKColor(250, 204, 21),
			IsAntialias = true
		};
		float num2 = rect.Top + 112f;
		_rectCtrlMuteBtn = new SKRect(rect.Left + 18f, num2, rect.Left + 88f, num2 + 26f);
		canvas.DrawRoundRect(_rectCtrlMuteBtn, 8f, 8f, paint);
		DrawText(canvas, _systemHud.IsMuted ? "Mute" : "Volume", _rectCtrlMuteBtn.Left + 11f, _rectCtrlMuteBtn.MidY + 4f, 10.5f, _systemHud.IsMuted ? ParseColor(p.WarnHex) : sKColor, bold: true);
		_rectCtrlVolBar = new SKRect(rect.Left + 98f, num2 + 5f, rect.Right - 58f, num2 + 21f);
		SKRect rect2 = new SKRect(_rectCtrlVolBar.Left, _rectCtrlVolBar.MidY - 3f, _rectCtrlVolBar.Right, _rectCtrlVolBar.MidY + 3f);
		canvas.DrawRoundRect(rect2, 3f, 3f, paint2);
		float num3 = (_systemHud.IsMuted ? 0f : ((float)_systemHud.VolumePercent / 100f));
		canvas.DrawRoundRect(new SKRect(rect2.Left, rect2.Top, rect2.Left + rect2.Width * num3, rect2.Bottom), 3f, 3f, paint3);
		DrawText(canvas, _systemHud.IsMuted ? "OFF" : $"{_systemHud.VolumePercent}%", rect.Right - 48f, num2 + 17f, 10.5f, color, bold: true);
		float num4 = rect.Top + 144f;
		SKRect rect3 = new SKRect(rect.Left + 18f, num4, rect.Left + 88f, num4 + 26f);
		canvas.DrawRoundRect(rect3, 8f, 8f, paint);
		DrawText(canvas, "Layar", rect3.Left + 14f, rect3.MidY + 4f, 10.5f, sKColor, bold: true);
		_rectCtrlBrightBar = new SKRect(rect.Left + 98f, num4 + 5f, rect.Right - 58f, num4 + 21f);
		SKRect rect4 = new SKRect(_rectCtrlBrightBar.Left, _rectCtrlBrightBar.MidY - 3f, _rectCtrlBrightBar.Right, _rectCtrlBrightBar.MidY + 3f);
		canvas.DrawRoundRect(rect4, 3f, 3f, paint2);
		float num5 = (float)_systemHud.BrightnessPercent / 100f;
		canvas.DrawRoundRect(new SKRect(rect4.Left, rect4.Top, rect4.Left + rect4.Width * num5, rect4.Bottom), 3f, 3f, paint4);
		DrawText(canvas, $"{_systemHud.BrightnessPercent}%", rect.Right - 48f, num4 + 17f, 10.5f, color, bold: true);
		float num6 = rect.Top + 178f;
		float num7 = 6f;
		float num8 = (rect.Width - 36f - num7 * 3f) / 4f;
		_rectCtrlMicBtn = new SKRect(rect.Left + 18f, num6, rect.Left + 18f + num8, num6 + 28f);
		_rectCtrlSnipBtn = new SKRect(_rectCtrlMicBtn.Right + num7, num6, _rectCtrlMicBtn.Right + num7 + num8, num6 + 28f);
		_rectCtrlTaskbarBtn = new SKRect(_rectCtrlSnipBtn.Right + num7, num6, _rectCtrlSnipBtn.Right + num7 + num8, num6 + 28f);
		_rectCtrlCmdBtn = new SKRect(_rectCtrlTaskbarBtn.Right + num7, num6, rect.Right - 18f, num6 + 28f);
		SKColor sKColor5 = (_privacy.IsMicMuted ? ParseColor(p.WarnHex) : (_privacy.IsMicActive ? new SKColor(245, 158, 11) : sKColor3));
		string text = (_privacy.IsMicMuted ? "Mic: Mute" : (_privacy.IsMicActive ? "Mic: Aktif" : "Mic: Siap"));
		using SKPaint paint5 = new SKPaint
		{
			Color = ((_privacy.IsMicMuted || _privacy.IsMicActive) ? sKColor5.WithAlpha(42) : sKColor4),
			IsAntialias = true
		};
		canvas.DrawRoundRect(_rectCtrlMicBtn, 9f, 9f, paint5);
		canvas.DrawRoundRect(_rectCtrlSnipBtn, 9f, 9f, paint);
		canvas.DrawRoundRect(_rectCtrlTaskbarBtn, 9f, 9f, paint);
		using SKPaint paint6 = new SKPaint
		{
			Color = sKColor2.WithAlpha(42),
			IsAntialias = true
		};
		canvas.DrawRoundRect(_rectCtrlCmdBtn, 9f, 9f, paint6);
		DrawCenteredText(canvas, text, _rectCtrlMicBtn, 10f, (_privacy.IsMicMuted || _privacy.IsMicActive) ? sKColor5 : sKColor, bold: true);
		DrawCenteredText(canvas, "Screenshot", _rectCtrlSnipBtn, 10f, sKColor, bold: true);
		DrawCenteredText(canvas, _settings.ReplaceTaskbar ? "Taskbar: Off" : "Taskbar: On", _rectCtrlTaskbarBtn, 10f, sKColor, bold: true);
		DrawCenteredText(canvas, "Command", _rectCtrlCmdBtn, 10f, sKColor2, bold: true);
	}

	private void DrawMetricCard(SKCanvas canvas, SKRect r, string label, string val, string sub, SKColor accent, ThemePalette p)
	{
		using SKPaint paint = new SKPaint
		{
			Color = ParseColor(p.CardHex),
			IsAntialias = true
		};
		canvas.DrawRoundRect(r, 11f, 11f, paint);
		DrawText(canvas, label, r.Left + 10f, r.Top + 17f, 10f, ParseColor(p.MutedHex), bold: true);
		DrawText(canvas, val, r.Left + 10f, r.Top + 44f, 19f, ParseColor(p.TextHex), bold: true);
		DrawText(canvas, sub, r.Left + 10f, r.Bottom - 9f, 10f, accent);
	}

	private void DrawFocusTimerPanel(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		SKColor color = ParseColor(p.AccentHex);
		SKColor color2 = ParseColor(p.TextHex);
		SKColor color3 = ParseColor(p.MutedHex);
		DrawText(canvas, "FOCUS TIMER", rect.Left + 22f, rect.Top + 26f, 10.5f, color3, bold: true);
		DrawText(canvas, TimeSpan.FromSeconds(_focusRemainSec).ToString("mm\\:ss"), rect.Left + 22f, rect.Top + 84f, 38f, color2, bold: true);
		DrawText(canvas, _focusRunning ? "Sedang berjalan · scroll untuk pindah mode" : "Jeda · klik tombol untuk mulai", rect.Left + 22f, rect.Bottom - 24f, 11f, color3);
		_rectFocusPlay = new SKRect(rect.Right - 154f, rect.MidY - 18f, rect.Right - 84f, rect.MidY + 18f);
		_rectFocusReset = new SKRect(rect.Right - 76f, rect.MidY - 18f, rect.Right - 18f, rect.MidY + 18f);
		using SKPaint paint = new SKPaint
		{
			Color = color,
			IsAntialias = true
		};
		using SKPaint paint2 = new SKPaint
		{
			Color = ParseColor(p.CardHex),
			IsAntialias = true
		};
		canvas.DrawRoundRect(_rectFocusPlay, 18f, 18f, paint);
		canvas.DrawRoundRect(_rectFocusReset, 18f, 18f, paint2);
		DrawText(canvas, _focusRunning ? "Jeda" : "Mulai", _rectFocusPlay.Left + 18f, _rectFocusPlay.MidY + 4.5f, 12f, ParseColor(p.SurfaceHex), bold: true);
		DrawText(canvas, "Reset", _rectFocusReset.Left + 13f, _rectFocusReset.MidY + 4.5f, 11f, color2, bold: true);
	}

	private void DrawShelfPanel(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		SKColor color = ParseColor(p.TextHex);
		SKColor sKColor = ParseColor(p.MutedHex);
		SKColor sKColor2 = ParseColor(p.AccentHex);
		_rectTabShelf = new SKRect(rect.Left + 18f, rect.Top + 14f, rect.Left + 110f, rect.Top + 38f);
		_rectTabClipboard = new SKRect(rect.Left + 116f, rect.Top + 14f, rect.Left + 232f, rect.Top + 38f);
		_rectShelfPickFile = ((!_shelfShowClipboard) ? new SKRect(rect.Right - 196f, rect.Top + 14f, rect.Right - 88f, rect.Top + 38f) : SKRect.Empty);
		_rectShelfClear = new SKRect(rect.Right - 82f, rect.Top + 14f, rect.Right - 18f, rect.Top + 38f);
		using SKPaint sKPaint = new SKPaint
		{
			Color = sKColor2.WithAlpha(42),
			IsAntialias = true
		};
		using SKPaint sKPaint2 = new SKPaint
		{
			Color = ParseColor(p.CardHex),
			IsAntialias = true
		};
		canvas.DrawRoundRect(_rectTabShelf, 12f, 12f, (!_shelfShowClipboard) ? sKPaint : sKPaint2);
		canvas.DrawRoundRect(_rectTabClipboard, 12f, 12f, _shelfShowClipboard ? sKPaint : sKPaint2);
		if (!_rectShelfPickFile.IsEmpty)
		{
			canvas.DrawRoundRect(_rectShelfPickFile, 12f, 12f, sKPaint);
		}
		canvas.DrawRoundRect(_rectShelfClear, 12f, 12f, sKPaint2);
		DrawCenteredText(canvas, $"Shelf ({_shelf.Files.Count})", _rectTabShelf, 10.5f, (!_shelfShowClipboard) ? sKColor2 : sKColor, bold: true);
		DrawCenteredText(canvas, $"Clipboard ({_shelf.ClipboardHistory.Count})", _rectTabClipboard, 10.5f, _shelfShowClipboard ? sKColor2 : sKColor, bold: true);
		if (!_rectShelfPickFile.IsEmpty)
		{
			DrawCenteredText(canvas, "+ QR File ke HP", _rectShelfPickFile, 10f, sKColor2, bold: true);
		}
		DrawCenteredText(canvas, "Bersihkan", _rectShelfClear, 10f, sKColor, bold: true);
		if (!_shelfShowClipboard)
		{
			LocalShareSession currentSession = _localShare.CurrentSession;
			if (currentSession != null)
			{
				SKRect rect2 = new SKRect(rect.Left + 18f, rect.Top + 48f, rect.Right - 18f, rect.Bottom - 14f);
				canvas.DrawRoundRect(rect2, 14f, 14f, sKPaint2);
				SKRect rect3 = new SKRect(rect2.Left + 12f, rect2.Top + 12f, rect2.Left + 114f, rect2.Top + 114f);
				using SKPaint paint = new SKPaint
				{
					Color = SKColors.White,
					IsAntialias = true
				};
				canvas.DrawRoundRect(rect3, 10f, 10f, paint);
				if (currentSession.QrPngBytes.Length != 0)
				{
					try
					{
						using SKBitmap sKBitmap = SKBitmap.Decode(currentSession.QrPngBytes);
						if (sKBitmap != null)
						{
							canvas.DrawBitmap(sKBitmap, SKRect.Inflate(rect3, -4f, -4f));
						}
					}
					catch
					{
					}
				}
				float num = rect3.Right + 14f;
				DrawText(canvas, "AIRDROP LOKAL · SCAN QR DARI HP", num, rect2.Top + 26f, 9.8f, sKColor2, bold: true);
				DrawText(canvas, Truncate(currentSession.FileName, 28), num, rect2.Top + 46f, 12.5f, color, bold: true);
				DrawText(canvas, Truncate(currentSession.DownloadUrl, 38), num, rect2.Top + 64f, 9.5f, sKColor);
				DrawText(canvas, "Pastikan HP & PC di jaringan Wi-Fi yang sama", num, rect2.Top + 80f, 9.2f, ParseColor(p.LiveHex));
				_rectShelfCopyQrUrl = new SKRect(num, rect2.Bottom - 34f, num + 96f, rect2.Bottom - 10f);
				_rectShelfCloseQr = new SKRect(num + 104f, rect2.Bottom - 34f, num + 196f, rect2.Bottom - 10f);
				canvas.DrawRoundRect(_rectShelfCopyQrUrl, 9f, 9f, sKPaint);
				using SKPaint paint2 = new SKPaint
				{
					Color = new SKColor(byte.MaxValue, byte.MaxValue, byte.MaxValue, 22),
					IsAntialias = true
				};
				canvas.DrawRoundRect(_rectShelfCloseQr, 9f, 9f, paint2);
				DrawCenteredText(canvas, "Salin Link", _rectShelfCopyQrUrl, 10f, sKColor2, bold: true);
				DrawCenteredText(canvas, "Tutup QR", _rectShelfCloseQr, 10f, color, bold: true);
				return;
			}
			if (_shelf.Files.Count == 0)
			{
				SKRect sKRect = new SKRect(rect.Left + 18f, rect.Top + 50f, rect.Right - 18f, rect.Bottom - 18f);
				using SKPaint paint3 = new SKPaint
				{
					Color = ParseColor(p.CardHex),
					IsAntialias = true
				};
				SKPaint sKPaint3 = new SKPaint();
				sKPaint3.Color = sKColor2.WithAlpha(120);
				sKPaint3.Style = SKPaintStyle.Stroke;
				sKPaint3.StrokeWidth = 1.4f;
				sKPaint3.PathEffect = SKPathEffect.CreateDash(new float[2] { 6f, 5f }, 0f);
				sKPaint3.IsAntialias = true;
				using SKPaint paint4 = sKPaint3;
				canvas.DrawRoundRect(sKRect, 14f, 14f, paint3);
				canvas.DrawRoundRect(sKRect, 14f, 14f, paint4);
				DrawCenteredText(canvas, "Tarik file ke sini atau klik '+ QR File ke HP' untuk AirDrop via Wi-Fi", sKRect, 11f, sKColor, bold: true);
				return;
			}
			float num2 = (rect.Width - 56f) / 3f;
			int num3 = Math.Min(3, _shelf.Files.Count);
			for (int i = 0; i < num3; i++)
			{
				ShelfFileItem shelfFileItem = _shelf.Files[i];
				SKRect sKRect2 = new SKRect(rect.Left + 18f + (float)i * (num2 + 10f), rect.Top + 50f, rect.Left + 18f + (float)i * (num2 + 10f) + num2, rect.Top + 128f);
				using SKPaint paint5 = new SKPaint
				{
					Color = ParseColor(p.CardHex),
					IsAntialias = true
				};
				canvas.DrawRoundRect(sKRect2, 12f, 12f, paint5);
				DrawText(canvas, shelfFileItem.Extension, sKRect2.Left + 10f, sKRect2.Top + 20f, 10f, sKColor2, bold: true);
				DrawText(canvas, Truncate(shelfFileItem.FileName, 16), sKRect2.Left + 10f, sKRect2.Top + 42f, 11f, color, bold: true);
				DrawText(canvas, shelfFileItem.SizeText, sKRect2.Left + 10f, sKRect2.Bottom - 11f, 9.5f, sKColor);
				if (File.Exists(shelfFileItem.FullPath))
				{
					SKRect sKRect3 = new SKRect(sKRect2.Right - 58f, sKRect2.Bottom - 26f, sKRect2.Right - 7f, sKRect2.Bottom - 6f);
					canvas.DrawRoundRect(sKRect3, 7f, 7f, sKPaint);
					DrawCenteredText(canvas, "QR HP", sKRect3, 9f, sKColor2, bold: true);
					_shelfQrBtnRects.Add((sKRect3, shelfFileItem.FullPath));
				}
				_shelfItemRects.Add((sKRect2, shelfFileItem.FullPath, true));
			}
			DrawText(canvas, "Klik kartu untuk buka · Klik 'QR HP' untuk kirim ke HP via Wi-Fi", rect.Left + 20f, rect.Bottom - 16f, 10f, sKColor);
			return;
		}
		int num4 = Math.Min(3, _shelf.ClipboardHistory.Count);
		if (num4 == 0)
		{
			DrawText(canvas, "Belum ada riwayat teks clipboard.", rect.Left + 20f, rect.Top + 86f, 12f, sKColor);
			return;
		}
		for (int j = 0; j < num4; j++)
		{
			ClipboardEntry clipboardEntry = _shelf.ClipboardHistory[j];
			SKRect sKRect4 = new SKRect(rect.Left + 18f, rect.Top + 48f + (float)(j * 44), rect.Right - 18f, rect.Top + 84f + (float)(j * 44));
			using SKPaint paint6 = new SKPaint
			{
				Color = ParseColor(p.CardHex),
				IsAntialias = true
			};
			canvas.DrawRoundRect(sKRect4, 10f, 10f, paint6);
			if (clipboardEntry.IsPinned)
			{
				using SKPaint paint7 = new SKPaint
				{
					Color = new SKColor(250, 204, 21, 110),
					Style = SKPaintStyle.Stroke,
					StrokeWidth = 1f,
					IsAntialias = true
				};
				canvas.DrawRoundRect(sKRect4, 10f, 10f, paint7);
			}
			DrawText(canvas, Truncate(clipboardEntry.Text.Replace("\r", " ").Replace("\n", " "), 46), sKRect4.Left + 12f, sKRect4.MidY + 4f, 11f, color);
			SKRect sKRect5 = new SKRect(sKRect4.Right - 34f, sKRect4.Top + 6f, sKRect4.Right - 8f, sKRect4.Bottom - 6f);
			using SKPaint paint8 = new SKPaint
			{
				Color = (clipboardEntry.IsPinned ? new SKColor(250, 204, 21, 46) : new SKColor(byte.MaxValue, byte.MaxValue, byte.MaxValue, 16)),
				IsAntialias = true
			};
			canvas.DrawRoundRect(sKRect5, 7f, 7f, paint8);
			DrawVectorStar(canvas, sKRect5.MidX, sKRect5.MidY, 5.2f, clipboardEntry.IsPinned ? new SKColor(250, 204, 21) : sKColor);
			_clipPinBtnRects.Add((sKRect5, clipboardEntry.Text));
			_shelfItemRects.Add((sKRect4, clipboardEntry.Text, false));
		}
	}

	private void DrawCalendarPanel(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		SKColor color = ParseColor(p.AccentHex);
		SKColor sKColor = ParseColor(p.TextHex);
		SKColor sKColor2 = ParseColor(p.MutedHex);
		SKColor color2 = ParseColor(p.CardHex);
		SKColor sKColor3 = ParseColor(p.LiveHex);
		float num = rect.Left + 16f;
		float num2 = rect.Left + 266f;
		string text = _calendarMonth.ToString("MMM yyyy", CultureInfo.CurrentCulture);
		DrawText(canvas, text, num + 2f, rect.Top + 26f, 13f, sKColor, bold: true);
		_rectCalToday = new SKRect(num2 - 108f, rect.Top + 10f, num2 - 56f, rect.Top + 31f);
		_rectCalPrev = new SKRect(num2 - 52f, rect.Top + 10f, num2 - 28f, rect.Top + 31f);
		_rectCalNext = new SKRect(num2 - 24f, rect.Top + 10f, num2, rect.Top + 31f);
		using SKPaint paint = new SKPaint
		{
			Color = color2,
			IsAntialias = true
		};
		canvas.DrawRoundRect(_rectCalToday, 8f, 8f, paint);
		canvas.DrawRoundRect(_rectCalPrev, 8f, 8f, paint);
		canvas.DrawRoundRect(_rectCalNext, 8f, 8f, paint);
		DrawText(canvas, "Hari ini", _rectCalToday.Left + 6f, _rectCalToday.MidY + 3.5f, 9.5f, color, bold: true);
		DrawText(canvas, "<", _rectCalPrev.MidX - 3.5f, _rectCalPrev.MidY + 4f, 11f, sKColor, bold: true);
		DrawText(canvas, ">", _rectCalNext.MidX - 3.5f, _rectCalNext.MidY + 4f, 11f, sKColor, bold: true);
		string[] array = new string[7] { "Sn", "Sl", "Rb", "Km", "Jm", "Sb", "Mg" };
		float num3 = (num2 - num) / 7f;
		for (int i = 0; i < 7; i++)
		{
			DrawText(canvas, array[i], num + (float)i * num3 + 9f, rect.Top + 50f, 9.5f, sKColor2, bold: true);
		}
		int num4 = (int)(_calendarMonth.DayOfWeek + 6) % 7;
		int num5 = DateTime.DaysInMonth(_calendarMonth.Year, _calendarMonth.Month);
		DateTime today = DateTime.Today;
		for (int j = 1; j <= num5; j++)
		{
			int num6 = num4 + j - 1;
			int num7 = num6 / 7;
			int num8 = num6 % 7;
			float num9 = num + (float)num8 * num3 + num3 / 2f;
			float num10 = rect.Top + 71f + (float)num7 * 26f;
			bool flag = _calendarMonth.Year == today.Year && _calendarMonth.Month == today.Month && j == today.Day;
			if (flag)
			{
				using SKPaint paint2 = new SKPaint
				{
					Color = color,
					IsAntialias = true
				};
				canvas.DrawCircle(num9, num10 - 3.5f, 10.5f, paint2);
			}
			string text2 = j.ToString();
			DrawText(canvas, text2, num9 - ((text2.Length == 1) ? 3f : 6.5f), num10, 10.5f, flag ? ParseColor(p.SurfaceHex) : ((num8 >= 5) ? sKColor2 : sKColor), flag);
		}
		using SKPaint paint3 = new SKPaint
		{
			Color = new SKColor(byte.MaxValue, byte.MaxValue, byte.MaxValue, 18)
		};
		canvas.DrawRect(num2 + 8f, rect.Top + 10f, 1f, rect.Height - 22f, paint3);
		float num11 = num2 + 16f;
		float num12 = rect.Right - 14f;
		_rectCalWeatherCard = new SKRect(num11, rect.Top + 10f, num12, rect.Top + 66f);
		canvas.DrawRoundRect(_rectCalWeatherCard, 11f, 11f, paint);
		WeatherSnapshot weather = _weatherTodo.Weather;
		string text3 = (weather.Available ? $"{weather.TempC:0.#}°C" : "--°C");
		DrawText(canvas, text3, _rectCalWeatherCard.Left + 10f, _rectCalWeatherCard.Top + 26f, 17f, color, bold: true);
		DrawText(canvas, Truncate(weather.Condition, 15), _rectCalWeatherCard.Left + 68f, _rectCalWeatherCard.Top + 24f, 10.5f, sKColor, bold: true);
		DrawText(canvas, Truncate(weather.City + " · klik segarkan", 24), _rectCalWeatherCard.Left + 10f, _rectCalWeatherCard.Bottom - 10f, 9.5f, sKColor2);
		float num13 = rect.Top + 76f;
		IReadOnlyList<TodoItem> todos = _weatherTodo.Todos;
		DrawText(canvas, $"TO-DO ({todos.Count})", num11 + 2f, num13 + 12f, 9.5f, sKColor2, bold: true);
		_rectCalAddTodoBtn = new SKRect(num12 - 64f, num13, num12, num13 + 20f);
		using SKPaint paint4 = new SKPaint
		{
			Color = color.WithAlpha(42),
			IsAntialias = true
		};
		canvas.DrawRoundRect(_rectCalAddTodoBtn, 8f, 8f, paint4);
		DrawText(canvas, "+ Tambah", _rectCalAddTodoBtn.Left + 7f, _rectCalAddTodoBtn.MidY + 3.5f, 9.5f, color, bold: true);
		if (todos.Count == 0)
		{
			SKRect rect2 = new SKRect(num11, num13 + 26f, num12, rect.Bottom - 14f);
			canvas.DrawRoundRect(rect2, 10f, 10f, paint);
			DrawText(canvas, "Belum ada tugas.", rect2.Left + 10f, rect2.Top + 26f, 10.5f, sKColor2);
			DrawText(canvas, "Klik '+ Tambah' atau", rect2.Left + 10f, rect2.Top + 44f, 9.5f, sKColor2);
			DrawText(canvas, "ketik 'todo ...'", rect2.Left + 10f, rect2.Top + 58f, 9.5f, color, bold: true);
			return;
		}
		int num14 = Math.Min(4, todos.Count);
		for (int k = 0; k < num14; k++)
		{
			TodoItem todoItem = todos[k];
			SKRect sKRect = new SKRect(num11, num13 + 26f + (float)(k * 31), num12, num13 + 53f + (float)(k * 31));
			canvas.DrawRoundRect(sKRect, 8f, 8f, paint);
			SKRect rect3 = new SKRect(sKRect.Left + 7f, sKRect.MidY - 6f, sKRect.Left + 19f, sKRect.MidY + 6f);
			using SKPaint paint5 = new SKPaint
			{
				Color = (todoItem.Done ? sKColor3 : sKColor2),
				Style = SKPaintStyle.Stroke,
				StrokeWidth = 1.3f,
				IsAntialias = true
			};
			if (todoItem.Done)
			{
				using SKPaint paint6 = new SKPaint
				{
					Color = sKColor3,
					IsAntialias = true
				};
				canvas.DrawRoundRect(rect3, 3f, 3f, paint6);
			}
			else
			{
				canvas.DrawRoundRect(rect3, 3f, 3f, paint5);
			}
			DrawText(canvas, Truncate(todoItem.Text, 21), sKRect.Left + 25f, sKRect.MidY + 3.8f, 10f, todoItem.Done ? sKColor2 : sKColor, !todoItem.Done);
			_todoRowRects.Add((sKRect, todoItem.Id));
		}
	}

	private void DrawSystemHud(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		HudEvent activeHud = _sm.ActiveHud;
		if (activeHud == null)
		{
			return;
		}
		SKColor sKColor = ((activeHud.Kind == HudKind.Brightness) ? new SKColor(250, 204, 21) : (activeHud.IsMuted ? ParseColor(p.WarnHex) : ParseColor(p.AccentHex)));
		SKColor sKColor2 = ParseColor(p.TextHex);
		ParseColor(p.MutedHex);
		float num = rect.Left + 20f;
		float midY = rect.MidY;
		using SKPaint paint = new SKPaint
		{
			Color = sKColor,
			IsAntialias = true,
			Style = SKPaintStyle.Fill
		};
		if (activeHud.Kind == HudKind.Brightness)
		{
			canvas.DrawCircle(num, midY, 5.5f, paint);
			using SKPaint paint2 = new SKPaint
			{
				Color = sKColor,
				IsAntialias = true,
				StrokeWidth = 1.6f
			};
			for (int i = 0; i < 8; i++)
			{
				float x = (float)i * (float)Math.PI / 4f;
				canvas.DrawLine(num + MathF.Cos(x) * 7.5f, midY + MathF.Sin(x) * 7.5f, num + MathF.Cos(x) * 10f, midY + MathF.Sin(x) * 10f, paint2);
			}
		}
		else
		{
			canvas.DrawRect(num - 7f, midY - 3.5f, 4f, 7f, paint);
			using SKPath sKPath = new SKPath();
			sKPath.MoveTo(num - 3f, midY - 3.5f);
			sKPath.LineTo(num + 2f, midY - 7.5f);
			sKPath.LineTo(num + 2f, midY + 7.5f);
			sKPath.LineTo(num - 3f, midY + 3.5f);
			sKPath.Close();
			canvas.DrawPath(sKPath, paint);
			using SKPaint paint3 = new SKPaint
			{
				Color = sKColor,
				IsAntialias = true,
				Style = SKPaintStyle.Stroke,
				StrokeWidth = 1.5f
			};
			if (activeHud.IsMuted)
			{
				canvas.DrawLine(num + 4.5f, midY - 3.5f, num + 10.5f, midY + 3.5f, paint3);
				canvas.DrawLine(num + 10.5f, midY - 3.5f, num + 4.5f, midY + 3.5f, paint3);
			}
			else if (activeHud.Value > 0)
			{
				canvas.DrawArc(new SKRect(num + 1f, midY - 5f, num + 8f, midY + 5f), -50f, 100f, useCenter: false, paint3);
				if (activeHud.Value >= 50)
				{
					canvas.DrawArc(new SKRect(num + 3f, midY - 8f, num + 12f, midY + 8f), -50f, 100f, useCenter: false, paint3);
				}
			}
		}
		SKRect rect2 = new SKRect(rect.Left + 42f, rect.MidY - 3.5f, rect.Right - 54f, rect.MidY + 3.5f);
		using SKPaint paint4 = new SKPaint
		{
			Color = new SKColor(byte.MaxValue, byte.MaxValue, byte.MaxValue, 34),
			IsAntialias = true
		};
		using SKPaint paint5 = new SKPaint
		{
			Color = sKColor,
			IsAntialias = true
		};
		canvas.DrawRoundRect(rect2, 3.5f, 3.5f, paint4);
		float num2 = (activeHud.IsMuted ? 0f : Math.Clamp((float)activeHud.Value / 100f, 0f, 1f));
		if (num2 > 0.005f)
		{
			canvas.DrawRoundRect(new SKRect(rect2.Left, rect2.Top, rect2.Left + rect2.Width * num2, rect2.Bottom), 3.5f, 3.5f, paint5);
		}
		string text = (activeHud.IsMuted ? "Mute" : $"{activeHud.Value}%");
		DrawText(canvas, text, rect.Right - 44f, rect.MidY + 4.2f, 11f, activeHud.IsMuted ? sKColor : sKColor2, bold: true);
	}

	private void DrawDeviceAlert(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		DeviceAlertEvent activeDeviceAlert = _sm.ActiveDeviceAlert;
		if (activeDeviceAlert == null)
		{
			return;
		}
		SKColor sKColor = ParseColor(activeDeviceAlert.AccentHex);
		SKColor color = ParseColor(p.TextHex);
		SKColor color2 = ParseColor(p.MutedHex);
		SKColor color3 = ParseColor(p.CardHex);
		if (activeDeviceAlert.Kind == DeviceAlertKind.WellnessReminder)
		{
			DrawMascotBot(canvas, rect.Left + 34f, rect.MidY + 3f, 1.15f, sKColor);
			DrawText(canvas, Truncate(activeDeviceAlert.Title, 34), rect.Left + 64f, rect.Top + 26f, 12.5f, color, bold: true);
			DrawText(canvas, Truncate(activeDeviceAlert.Subtitle, 48), rect.Left + 64f, rect.Top + 43f, 10f, color2);
			_rectWellnessDone = new SKRect(rect.Left + 64f, rect.Bottom - 31f, rect.Left + 148f, rect.Bottom - 9f);
			_rectWellnessSnooze = new SKRect(rect.Left + 156f, rect.Bottom - 31f, rect.Left + 244f, rect.Bottom - 9f);
			using SKPaint paint = new SKPaint
			{
				Color = sKColor,
				IsAntialias = true
			};
			using SKPaint paint2 = new SKPaint
			{
				Color = color3,
				IsAntialias = true
			};
			canvas.DrawRoundRect(_rectWellnessDone, 10f, 10f, paint);
			canvas.DrawRoundRect(_rectWellnessSnooze, 10f, 10f, paint2);
			DrawCenteredText(canvas, "Sudah", _rectWellnessDone, 10.5f, ParseColor(p.SurfaceHex), bold: true);
			DrawCenteredText(canvas, "Tunda 15m", _rectWellnessSnooze, 10f, color, bold: true);
			return;
		}
		float num = rect.Left + 24f;
		float midY = rect.MidY;
		using SKPaint paint3 = new SKPaint
		{
			Color = sKColor.WithAlpha(42),
			IsAntialias = true
		};
		canvas.DrawCircle(num, midY, 14f, paint3);
		DeviceAlertKind kind = activeDeviceAlert.Kind;
		if ((uint)kind <= 1u)
		{
			using SKPaint paint4 = new SKPaint
			{
				Color = sKColor,
				Style = SKPaintStyle.Stroke,
				StrokeWidth = 1.65f,
				StrokeCap = SKStrokeCap.Round,
				StrokeJoin = SKStrokeJoin.Round,
				IsAntialias = true
			};
			using SKPath sKPath = new SKPath();
			sKPath.MoveTo(num - 3.2f, midY - 3.2f);
			sKPath.LineTo(num + 3.6f, midY + 3.2f);
			sKPath.LineTo(num, midY + 6.5f);
			sKPath.LineTo(num, midY - 6.5f);
			sKPath.LineTo(num + 3.6f, midY - 3.2f);
			sKPath.LineTo(num - 3.2f, midY + 3.2f);
			canvas.DrawPath(sKPath, paint4);
		}
		else if (activeDeviceAlert.Kind == DeviceAlertKind.ChargerConnected)
		{
			using SKPaint paint5 = new SKPaint
			{
				Color = sKColor,
				Style = SKPaintStyle.Fill,
				IsAntialias = true
			};
			using SKPath sKPath2 = new SKPath();
			sKPath2.MoveTo(num + 1.2f, midY - 7.5f);
			sKPath2.LineTo(num - 4.5f, midY + 1f);
			sKPath2.LineTo(num - 0.3f, midY + 1f);
			sKPath2.LineTo(num - 1.5f, midY + 7.5f);
			sKPath2.LineTo(num + 4.5f, midY - 1f);
			sKPath2.LineTo(num + 0.3f, midY - 1f);
			sKPath2.Close();
			canvas.DrawPath(sKPath2, paint5);
		}
		else
		{
			using SKPaint paint6 = new SKPaint
			{
				Color = sKColor,
				Style = SKPaintStyle.Stroke,
				StrokeWidth = 1.5f,
				IsAntialias = true
			};
			using SKPaint paint7 = new SKPaint
			{
				Color = sKColor,
				Style = SKPaintStyle.Fill,
				IsAntialias = true
			};
			SKRect rect2 = new SKRect(num - 7.5f, midY - 4.5f, num + 5.5f, midY + 4.5f);
			canvas.DrawRoundRect(rect2, 2f, 2f, paint6);
			canvas.DrawRect(num + 6f, midY - 2f, 1.8f, 4f, paint7);
			float num2 = Math.Clamp((float)(activeDeviceAlert.BatteryPercent ?? 50) / 100f, 0.1f, 1f) * (rect2.Width - 3.2f);
			canvas.DrawRoundRect(new SKRect(rect2.Left + 1.6f, rect2.Top + 1.6f, rect2.Left + 1.6f + num2, rect2.Bottom - 1.6f), 1f, 1f, paint7);
		}
		DrawText(canvas, Truncate(activeDeviceAlert.Title, 26), rect.Left + 46f, rect.Top + 20f, 11.5f, color, bold: true);
		DrawText(canvas, Truncate(activeDeviceAlert.Subtitle, 36), rect.Left + 46f, rect.Top + 36f, 9.8f, color2);
		if (activeDeviceAlert.BatteryPercent.HasValue)
		{
			SKRect sKRect = new SKRect(rect.Right - 54f, rect.MidY - 10f, rect.Right - 14f, rect.MidY + 10f);
			using SKPaint paint8 = new SKPaint
			{
				Color = sKColor.WithAlpha(44),
				IsAntialias = true
			};
			canvas.DrawRoundRect(sKRect, 10f, 10f, paint8);
			DrawCenteredText(canvas, $"{activeDeviceAlert.BatteryPercent.Value}%", sKRect, 10f, sKColor, bold: true);
			return;
		}
		using SKPaint paint9 = new SKPaint
		{
			Color = sKColor,
			IsAntialias = true
		};
		canvas.DrawCircle(rect.Right - 18f, rect.MidY, 4.5f, paint9);
	}

	private static void DrawCenteredText(SKCanvas canvas, string text, SKRect box, float size, SKColor color, bool bold = false)
	{
		using SKTypeface typeface = SKTypeface.FromFamilyName("Segoe UI", bold ? SKFontStyle.Bold : SKFontStyle.Normal);
		using SKFont sKFont = new SKFont(typeface, size)
		{
			Subpixel = true
		};
		float num = sKFont.MeasureText(text);
		float x = box.MidX - num / 2f;
		float y = box.MidY + size * 0.35f;
		using SKPaint paint = new SKPaint
		{
			Color = color,
			IsAntialias = true
		};
		canvas.DrawText(text, x, y, SKTextAlign.Left, sKFont, paint);
	}

	private static void DrawVectorStar(SKCanvas canvas, float cx, float cy, float outerR, SKColor color)
	{
		using SKPath sKPath = new SKPath();
		float num = outerR * 0.45f;
		for (int i = 0; i < 10; i++)
		{
			float num2 = ((i % 2 == 0) ? outerR : num);
			float x = -(float)Math.PI / 2f + (float)i * (float)Math.PI / 5f;
			float x2 = cx + MathF.Cos(x) * num2;
			float y = cy + MathF.Sin(x) * num2;
			if (i == 0)
			{
				sKPath.MoveTo(x2, y);
			}
			else
			{
				sKPath.LineTo(x2, y);
			}
		}
		sKPath.Close();
		using SKPaint paint = new SKPaint
		{
			Color = color,
			Style = SKPaintStyle.Fill,
			IsAntialias = true
		};
		canvas.DrawPath(sKPath, paint);
	}

	private void DrawCommandBar(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		SKColor color = ParseColor(p.AccentHex);
		SKColor color2 = ParseColor(p.TextHex);
		SKColor color3 = ParseColor(p.MutedHex);
		SKColor sKColor = ParseColor(p.CardHex);
		float num = rect.Top + 60f;
		int num2 = Math.Min(4, _commandResults.Count);
		for (int i = 0; i < num2; i++)
		{
			CommandResult commandResult = _commandResults[i];
			bool flag = i == _commandSelectedIndex;
			SKRect sKRect = new SKRect(rect.Left + 16f, num + (float)i * 42f, rect.Right - 16f, num + (float)i * 42f + 36f);
			using SKPaint paint = new SKPaint
			{
				Color = (flag ? color.WithAlpha(44) : sKColor),
				IsAntialias = true
			};
			canvas.DrawRoundRect(sKRect, 10f, 10f, paint);
			if (flag)
			{
				using SKPaint paint2 = new SKPaint
				{
					Color = color.WithAlpha(150),
					Style = SKPaintStyle.Stroke,
					StrokeWidth = 1f,
					IsAntialias = true
				};
				canvas.DrawRoundRect(sKRect, 10f, 10f, paint2);
			}
			SKRect rect2 = new SKRect(sKRect.Left + 8f, sKRect.MidY - 9f, sKRect.Left + 58f, sKRect.MidY + 9f);
			using SKPaint paint3 = new SKPaint
			{
				Color = color.WithAlpha((byte)(flag ? 75 : 36)),
				IsAntialias = true
			};
			canvas.DrawRoundRect(rect2, 6f, 6f, paint3);
			DrawText(canvas, commandResult.Badge, rect2.Left + 6f, rect2.MidY + 3.5f, 8.8f, color, bold: true);
			DrawText(canvas, Truncate(commandResult.Title, 44), sKRect.Left + 66f, sKRect.Top + 15f, 11.5f, color2, bold: true);
			DrawText(canvas, Truncate(commandResult.Subtitle, 52), sKRect.Left + 66f, sKRect.Top + 29f, 9.5f, color3);
			_commandResultRects.Add((sKRect, commandResult));
		}
	}

	private void DrawTrayPanel(SKCanvas canvas, SKRect rect, ThemePalette p)
	{
		SKColor sKColor = ParseColor(p.AccentHex);
		SKColor color = ParseColor(p.TextHex);
		SKColor sKColor2 = ParseColor(p.MutedHex);
		SKColor color2 = ParseColor(p.CardHex);
		IReadOnlyList<NotificationItem> history = _notifs.History;
		IReadOnlyList<TrayIconEntry> icons = _trayPanel.Icons;
		_rectTrayTabNotifs = new SKRect(rect.Left + 18f, rect.Top + 8f, rect.Left + 144f, rect.Top + 31f);
		_rectTrayTabIcons = new SKRect(rect.Left + 150f, rect.Top + 8f, rect.Left + 266f, rect.Top + 31f);
		_rectTrayRefresh = new SKRect(rect.Right - 88f, rect.Top + 8f, rect.Right - 18f, rect.Top + 31f);
		_rectTrayPrevPage = SKRect.Empty;
		_rectTrayNextPage = SKRect.Empty;
		using SKPaint sKPaint = new SKPaint
		{
			Color = sKColor.WithAlpha(42),
			IsAntialias = true
		};
		using SKPaint sKPaint2 = new SKPaint
		{
			Color = color2,
			IsAntialias = true
		};
		canvas.DrawRoundRect(_rectTrayTabNotifs, 11f, 11f, (!_trayShowIcons) ? sKPaint : sKPaint2);
		canvas.DrawRoundRect(_rectTrayTabIcons, 11f, 11f, _trayShowIcons ? sKPaint : sKPaint2);
		canvas.DrawRoundRect(_rectTrayRefresh, 11f, 11f, sKPaint2);
		DrawText(canvas, $"Notifikasi ({history.Count})", _rectTrayTabNotifs.Left + 11f, _rectTrayTabNotifs.MidY + 4f, 10.5f, (!_trayShowIcons) ? sKColor : sKColor2, bold: true);
		DrawText(canvas, $"Ikon Tray ({icons.Count})", _rectTrayTabIcons.Left + 11f, _rectTrayTabIcons.MidY + 4f, 10.5f, _trayShowIcons ? sKColor : sKColor2, bold: true);
		DrawText(canvas, (!_trayShowIcons) ? "Bersihkan" : "Segarkan", _rectTrayRefresh.Left + 10f, _rectTrayRefresh.MidY + 4f, 10f, sKColor2, bold: true);
		if (!_trayShowIcons)
		{
			if (history.Count == 0)
			{
				SKRect rect2 = new SKRect(rect.Left + 18f, rect.Top + 42f, rect.Right - 18f, rect.Bottom - 16f);
				canvas.DrawRoundRect(rect2, 12f, 12f, sKPaint2);
				DrawText(canvas, "Belum ada notifikasi · Telegram & notif Windows muncul di sini", rect2.Left + 14f, rect2.MidY + 4f, 10.5f, sKColor2);
				return;
			}
			int num = Math.Max(1, (history.Count + 3 - 1) / 3);
			_trayNotifPage = Math.Clamp(_trayNotifPage, 0, num - 1);
			if (num > 1)
			{
				_rectTrayPrevPage = new SKRect(rect.Right - 164f, rect.Top + 8f, rect.Right - 140f, rect.Top + 31f);
				_rectTrayNextPage = new SKRect(rect.Right - 116f, rect.Top + 8f, rect.Right - 92f, rect.Top + 31f);
				canvas.DrawRoundRect(_rectTrayPrevPage, 9f, 9f, sKPaint2);
				canvas.DrawRoundRect(_rectTrayNextPage, 9f, 9f, sKPaint2);
				DrawText(canvas, "<", _rectTrayPrevPage.MidX - 3.5f, _rectTrayPrevPage.MidY + 4f, 11f, color, bold: true);
				DrawText(canvas, $"{_trayNotifPage + 1}/{num}", rect.Right - 137f, rect.Top + 23f, 9.5f, sKColor2);
				DrawText(canvas, ">", _rectTrayNextPage.MidX - 3.5f, _rectTrayNextPage.MidY + 4f, 11f, color, bold: true);
			}
			int num2 = _trayNotifPage * 3;
			int num3 = Math.Min(3, history.Count - num2);
			for (int i = 0; i < num3; i++)
			{
				NotificationItem notificationItem = history[num2 + i];
				SKRect sKRect = new SKRect(rect.Left + 18f, rect.Top + 40f + (float)(i * 48), rect.Right - 18f, rect.Top + 82f + (float)(i * 48));
				canvas.DrawRoundRect(sKRect, 11f, 11f, sKPaint2);
				SKColor color3 = ParseColor(notificationItem.AccentHex);
				using SKPaint paint = new SKPaint
				{
					Color = color3,
					IsAntialias = true
				};
				canvas.DrawCircle(sKRect.Left + 16f, sKRect.MidY, 4.5f, paint);
				string text = Truncate(Truncate(notificationItem.Sender, 22) + " · " + Truncate(notificationItem.AppName, 16), 38);
				DrawText(canvas, text, sKRect.Left + 28f, sKRect.Top + 17f, 11.5f, color, bold: true);
				DrawText(canvas, notificationItem.Timestamp.ToString("HH:mm"), sKRect.Right - 44f, sKRect.Top + 17f, 9.5f, sKColor2);
				DrawText(canvas, Truncate(notificationItem.Message, 54), sKRect.Left + 28f, sKRect.Top + 34f, 10.5f, sKColor2);
				_trayNotifRects.Add((sKRect, notificationItem));
			}
			return;
		}
		if (_trayPanel.IsCapturing || icons.Count == 0)
		{
			SKRect rect3 = new SKRect(rect.Left + 18f, rect.Top + 42f, rect.Right - 18f, rect.Bottom - 16f);
			canvas.DrawRoundRect(rect3, 12f, 12f, sKPaint2);
			DrawText(canvas, _trayPanel.StatusText, rect3.Left + 14f, rect3.MidY + 4f, 11.5f, sKColor2);
			return;
		}
		float num4 = 8f;
		float num5 = (rect.Width - 36f - num4 * 5f) / 6f;
		float num6 = 56f;
		int num7 = Math.Min(icons.Count, 12);
		for (int j = 0; j < num7; j++)
		{
			TrayIconEntry trayIconEntry = icons[j];
			int num8 = j / 6;
			int num9 = j % 6;
			float num10 = rect.Left + 18f + (float)num9 * (num5 + num4);
			float num11 = rect.Top + 40f + (float)num8 * (num6 + num4);
			SKRect sKRect2 = new SKRect(num10, num11, num10 + num5, num11 + num6);
			canvas.DrawRoundRect(sKRect2, 10f, 10f, sKPaint2);
			if (trayIconEntry.IconPngBytes != null && trayIconEntry.IconPngBytes.Length != 0)
			{
				string key = $"{j}:{trayIconEntry.Name}";
				if (!_trayBmpCache.TryGetValue(key, out SKBitmap value))
				{
					try
					{
						value = SKBitmap.Decode(trayIconEntry.IconPngBytes);
						if (value != null)
						{
							_trayBmpCache[key] = value;
						}
					}
					catch
					{
						value = null;
					}
				}
				if (value != null)
				{
					canvas.DrawBitmap(dest: new SKRect(sKRect2.MidX - 13f, sKRect2.Top + 7f, sKRect2.MidX + 13f, sKRect2.Top + 33f), bitmap: value);
				}
			}
			else
			{
				string text2 = (string.IsNullOrEmpty(trayIconEntry.Name) ? "?" : trayIconEntry.Name.Substring(0, 1).ToUpperInvariant());
				DrawText(canvas, text2, sKRect2.MidX - 4f, sKRect2.Top + 26f, 13f, sKColor, bold: true);
			}
			DrawText(canvas, Truncate(trayIconEntry.Name, 9), sKRect2.Left + 6f, sKRect2.Bottom - 7f, 9f, sKColor2);
			_trayTileRects.Add((sKRect2, trayIconEntry));
		}
		DrawText(canvas, _trayPanel.StatusText, rect.Left + 18f, rect.Bottom - 8f, 9.5f, sKColor2);
	}

	private void DrawAlbumArt(SKCanvas canvas, SKRect rect, float radius, SKColor accent)
	{
		canvas.Save();
		canvas.ClipRoundRect(new SKRoundRect(rect, radius, radius), SKClipOperation.Intersect, antialias: true);
		if (_cachedArt != null)
		{
			canvas.DrawBitmap(_cachedArt, rect);
		}
		else
		{
			SKPaint sKPaint = new SKPaint();
			sKPaint.IsAntialias = true;
			sKPaint.Shader = SKShader.CreateLinearGradient(new SKPoint(rect.Left, rect.Top), new SKPoint(rect.Right, rect.Bottom), new SKColor[2]
			{
				accent,
				new SKColor(45, 212, 191)
			}, SKShaderTileMode.Clamp);
			using SKPaint paint = sKPaint;
			canvas.DrawRect(rect, paint);
			float num = MathF.Min(rect.Width, rect.Height) / 24f;
			float midX = rect.MidX;
			float midY = rect.MidY;
			using SKPaint paint2 = new SKPaint
			{
				Color = SKColors.White,
				IsAntialias = true
			};
			using SKPaint paint3 = new SKPaint
			{
				Color = SKColors.White,
				Style = SKPaintStyle.Stroke,
				StrokeWidth = 1.8f * num,
				StrokeCap = SKStrokeCap.Round,
				IsAntialias = true
			};
			canvas.DrawOval(midX - 3.6f * num, midY + 4.2f * num, 2.6f * num, 2f * num, paint2);
			canvas.DrawOval(midX + 3.4f * num, midY + 2.8f * num, 2.6f * num, 2f * num, paint2);
			canvas.DrawLine(midX - 1.3f * num, midY + 3.8f * num, midX - 1.3f * num, midY - 5.2f * num, paint3);
			canvas.DrawLine(midX + 5.7f * num, midY + 2.4f * num, midX + 5.7f * num, midY - 6.6f * num, paint3);
			canvas.DrawLine(midX - 1.3f * num, midY - 5.2f * num, midX + 5.7f * num, midY - 6.6f * num, paint3);
		}
		canvas.Restore();
	}

	private void UpdateAlbumArtCache(byte[]? bytes)
	{
		if (bytes == _cachedArtBytes)
		{
			return;
		}
		_cachedArtBytes = bytes;
		_cachedArt?.Dispose();
		_cachedArt = null;
		if (bytes == null || bytes.Length == 0)
		{
			return;
		}
		try
		{
			_cachedArt = SKBitmap.Decode(bytes);
		}
		catch
		{
		}
	}

	private void ResolveApproval(AgentDecision decision)
	{
		AgentApprovalRequest? pendingApproval = _pendingApproval;
		_pendingApproval = null;
		pendingApproval?.Resolve(decision);
		_sm.SetApprovalPending(pending: false);
		SyncTargetShape();
		Canvas.InvalidateVisual();
	}

	private void PickAndShareFileForAirDrop()
	{
		try
		{
			Microsoft.Win32.OpenFileDialog openFileDialog = new Microsoft.Win32.OpenFileDialog
			{
				Title = "Pilih Berkas untuk AirDrop Lokal (QR ke HP)",
				Filter = "Semua Berkas (*.*)|*.*"
			};
			if (openFileDialog.ShowDialog() == true && File.Exists(openFileDialog.FileName))
			{
				_shelf.AddFiles(new string[1] { openFileDialog.FileName });
				_localShare.StartSharing(openFileDialog.FileName);
				Canvas.InvalidateVisual();
			}
		}
		catch
		{
		}
	}

	private void OnNotchDragEnter(object sender, System.Windows.DragEventArgs e)
	{
		if (e.Data.GetDataPresent(System.Windows.DataFormats.FileDrop))
		{
			e.Effects = System.Windows.DragDropEffects.Copy;
			_shelfShowClipboard = false;
			_sm.OpenPanel(4);
			SyncTargetShape();
		}
	}

	private void OnNotchDrop(object sender, System.Windows.DragEventArgs e)
	{
		if (e.Data.GetDataPresent(System.Windows.DataFormats.FileDrop) && e.Data.GetData(System.Windows.DataFormats.FileDrop) is string[] paths)
		{
			_shelf.AddFiles(paths);
			_shelfShowClipboard = false;
			_sm.OpenPanel(4);
			SyncTargetShape();
		}
	}

	private void OnCanvasMouseEnter(object sender, System.Windows.Input.MouseEventArgs e)
	{
		_botHovered = true;
		_botHappyUntil = DateTime.UtcNow.AddSeconds(0.8);
		_sm.SetHovered(hovered: true, DateTime.UtcNow);
		SyncTargetShape();
	}

	private void OnCanvasMouseLeave(object sender, System.Windows.Input.MouseEventArgs e)
	{
		_botHovered = false;
		if (!InlineReplyBox.IsFocused && !CommandBarBox.IsFocused)
		{
			_sm.SetHovered(hovered: false, DateTime.UtcNow);
			SyncTargetShape();
		}
	}

	private void OnCanvasMouseWheel(object sender, MouseWheelEventArgs e)
	{
		if (_sm.CurrentSurface == IslandSurface.CommandBar)
		{
			if (_commandResults.Count > 0)
			{
				_commandSelectedIndex = (_commandSelectedIndex + ((e.Delta < 0) ? 1 : (-1)) + _commandResults.Count) % _commandResults.Count;
				Canvas.InvalidateVisual();
			}
			return;
		}
		_sm.CyclePanelMode((e.Delta > 0) ? 1 : (-1));
		if (_sm.CurrentSurface == IslandSurface.TrayPanel)
		{
			_trayPanel.CaptureAsync();
		}
		SyncTargetShape();
	}

	private void OnCanvasMouseLeftButtonDown(object sender, MouseButtonEventArgs e)
	{
		//IL_0007: Unknown result type (might be due to invalid IL or missing references)
		//IL_000c: Unknown result type (might be due to invalid IL or missing references)
		System.Windows.Point position = e.GetPosition(Canvas);
		SKPoint pt = new SKPoint((float)position.X, (float)position.Y);
		if (!((_rectMainPill.Height <= 14f) ? SKRect.Inflate(_rectMainPill, 10f, 10f) : _rectMainPill).Contains(pt))
		{
			return;
		}
		_botHappyUntil = DateTime.UtcNow.AddSeconds(1.1);
		if (_settings.SfxEnabled)
		{
			SfxService.PlayClick();
		}
		if (_sm.CurrentSurface == IslandSurface.Tucked)
		{
			_sm.Untuck(DateTime.UtcNow);
			SyncTargetShape();
			Canvas.InvalidateVisual();
			return;
		}
		if (_sm.CurrentSurface == IslandSurface.AgentApproval)
		{
			if (_rectApproveDeny.Contains(pt))
			{
				ResolveApproval(AgentDecision.Deny);
			}
			else if (_rectApproveAlways.Contains(pt))
			{
				ResolveApproval(AgentDecision.AllowAlwaysSession);
			}
			else if (_rectApproveAllow.Contains(pt))
			{
				ResolveApproval(AgentDecision.AllowOnce);
			}
			return;
		}
		if (_sm.CurrentSurface == IslandSurface.DeviceAlert)
		{
			if (!_rectWellnessDone.IsEmpty && _rectWellnessDone.Contains(pt))
			{
				_botCompanion.AcknowledgeBreak();
				_sm.DismissDeviceAlert();
				SyncTargetShape();
				Canvas.InvalidateVisual();
			}
			else if (!_rectWellnessSnooze.IsEmpty && _rectWellnessSnooze.Contains(pt))
			{
				_botCompanion.SnoozeBreak();
				_sm.DismissDeviceAlert();
				SyncTargetShape();
				Canvas.InvalidateVisual();
			}
			else
			{
				_sm.DismissDeviceAlert();
				SyncTargetShape();
				Canvas.InvalidateVisual();
			}
			return;
		}
		if (!_rectCloseBtn.IsEmpty && _rectCloseBtn.Contains(pt))
		{
			_sm.DismissNotification();
			SyncTargetShape();
			return;
		}
		if (!_rectPanelCloseBtn.IsEmpty && _rectPanelCloseBtn.Contains(pt))
		{
			if (_settings.NotchAutoHide)
			{
				_sm.Tuck();
			}
			else
			{
				_sm.OpenPanel(0);
			}
			SyncTargetShape();
			return;
		}
		foreach (var (sKRect, num) in _panelTabRects)
		{
			if (sKRect.Contains(pt))
			{
				_sm.OpenPanel(num);
				if (num == 6)
				{
					_trayShowIcons = false;
					_trayNotifPage = 0;
					_trayPanel.CaptureAsync();
				}
				SyncTargetShape();
				return;
			}
		}
		foreach (var (sKRect2, text) in _quickChipRects)
		{
			if (sKRect2.Contains(pt))
			{
				SendQuickReply(text);
				return;
			}
		}
		if (_sm.CurrentSurface == IslandSurface.CommandBar)
		{
			foreach (var (sKRect3, cmd) in _commandResultRects)
			{
				if (sKRect3.Contains(pt))
				{
					ExecuteCommandResult(cmd);
					break;
				}
			}
			return;
		}
		if (_sm.CurrentSurface == IslandSurface.MediaPanel)
		{
			if (!_rectMediaSeekBar.IsEmpty && _rectMediaSeekBar.Contains(pt))
			{
				TimeSpan target = MediaService.ComputeSeekPosition(pt.X, _rectMediaSeekTrack.Left, _rectMediaSeekTrack.Width, _media.Current.Duration);
				_media.SeekAsync(target);
				Canvas.InvalidateVisual();
				return;
			}
			if (_rectPrevBtn.Contains(pt))
			{
				_media.PreviousAsync();
				return;
			}
			if (_rectPlayBtn.Contains(pt))
			{
				_media.TogglePlayPauseAsync();
				return;
			}
			if (_rectNextBtn.Contains(pt))
			{
				_media.NextAsync();
				return;
			}
		}
		if (_sm.CurrentSurface == IslandSurface.HardwarePanel)
		{
			if (_rectCtrlMuteBtn.Contains(pt))
			{
				_systemHud.ToggleMute();
				Canvas.InvalidateVisual();
				return;
			}
			if (_rectCtrlVolBar.Contains(pt))
			{
				int volumePercent = (int)Math.Round(Math.Clamp((pt.X - _rectCtrlVolBar.Left) / Math.Max(1f, _rectCtrlVolBar.Width), 0f, 1f) * 100f);
				_systemHud.SetVolumePercent(volumePercent);
				Canvas.InvalidateVisual();
				return;
			}
			if (_rectCtrlBrightBar.Contains(pt))
			{
				int brightnessPercent = (int)Math.Round(Math.Clamp((pt.X - _rectCtrlBrightBar.Left) / Math.Max(1f, _rectCtrlBrightBar.Width), 0f, 1f) * 100f);
				_systemHud.SetBrightnessPercent(brightnessPercent);
				Canvas.InvalidateVisual();
				return;
			}
			if (_rectCtrlMicBtn.Contains(pt))
			{
				_privacy.ToggleMicMute();
				Canvas.InvalidateVisual();
				return;
			}
			if (_rectCtrlSnipBtn.Contains(pt))
			{
				try
				{
					Process.Start(new ProcessStartInfo("ms-screenclip:")
					{
						UseShellExecute = true
					});
					return;
				}
				catch
				{
					return;
				}
			}
			if (_rectCtrlTaskbarBtn.Contains(pt))
			{
				_toggleTaskbar();
				Canvas.InvalidateVisual();
				return;
			}
			if (_rectCtrlCmdBtn.Contains(pt))
			{
				OpenCommandBar();
				return;
			}
		}
		if (_sm.CurrentSurface == IslandSurface.FocusTimerPanel)
		{
			if (_rectFocusPlay.Contains(pt))
			{
				_focusRunning = !_focusRunning;
				_lastFocusTick = DateTime.UtcNow;
				_sm.SetTimerActive(_focusRunning);
				Canvas.InvalidateVisual();
				return;
			}
			if (_rectFocusReset.Contains(pt))
			{
				_focusRunning = false;
				_focusRemainSec = 1500;
				_sm.SetTimerActive(active: false);
				Canvas.InvalidateVisual();
				return;
			}
		}
		if (_sm.CurrentSurface == IslandSurface.ShelfPanel)
		{
			if (_rectTabShelf.Contains(pt))
			{
				_shelfShowClipboard = false;
				Canvas.InvalidateVisual();
				return;
			}
			if (_rectTabClipboard.Contains(pt))
			{
				_shelfShowClipboard = true;
				_localShare.StopSharing();
				Canvas.InvalidateVisual();
				return;
			}
			if (_rectShelfClear.Contains(pt))
			{
				if (_shelfShowClipboard)
				{
					_shelf.ClearClipboard();
					return;
				}
				_localShare.StopSharing();
				_shelf.ClearFiles();
				return;
			}
			if (!_rectShelfPickFile.IsEmpty && _rectShelfPickFile.Contains(pt))
			{
				PickAndShareFileForAirDrop();
				return;
			}
			if (!_rectShelfCloseQr.IsEmpty && _rectShelfCloseQr.Contains(pt))
			{
				_localShare.StopSharing();
				Canvas.InvalidateVisual();
				return;
			}
			if (!_rectShelfCopyQrUrl.IsEmpty && _rectShelfCopyQrUrl.Contains(pt))
			{
				string text2 = _localShare.CurrentSession?.DownloadUrl;
				if (!string.IsNullOrEmpty(text2))
				{
					try
					{
						System.Windows.Clipboard.SetText(text2);
						return;
					}
					catch
					{
						return;
					}
				}
				return;
			}
			foreach (var (sKRect4, filePath) in _shelfQrBtnRects)
			{
				if (sKRect4.Contains(pt))
				{
					_localShare.StartSharing(filePath);
					Canvas.InvalidateVisual();
					return;
				}
			}
			foreach (var (sKRect5, text3) in _clipPinBtnRects)
			{
				if (sKRect5.Contains(pt))
				{
					_shelf.TogglePinClipboard(text3);
					Canvas.InvalidateVisual();
					return;
				}
			}
			foreach (var (sKRect6, text4, flag) in _shelfItemRects)
			{
				if (sKRect6.Contains(pt))
				{
					if (flag)
					{
						AppLauncher.Launch(text4);
						return;
					}
					try
					{
						System.Windows.Clipboard.SetText(text4);
						return;
					}
					catch
					{
						return;
					}
				}
			}
		}
		if (_sm.CurrentSurface == IslandSurface.CalendarPanel)
		{
			if (_rectCalPrev.Contains(pt))
			{
				_calendarMonth = _calendarMonth.AddMonths(-1);
				Canvas.InvalidateVisual();
				return;
			}
			if (_rectCalNext.Contains(pt))
			{
				_calendarMonth = _calendarMonth.AddMonths(1);
				Canvas.InvalidateVisual();
				return;
			}
			if (_rectCalToday.Contains(pt))
			{
				_calendarMonth = new DateTime(DateTime.Today.Year, DateTime.Today.Month, 1);
				Canvas.InvalidateVisual();
				return;
			}
			if (_rectCalWeatherCard.Contains(pt))
			{
				_weatherTodo.RefreshWeatherAsync(force: true);
				return;
			}
			if (_rectCalAddTodoBtn.Contains(pt))
			{
				OpenCommandBar("todo ");
				return;
			}
			foreach (var todoRowRect in _todoRowRects)
			{
				var (sKRect7, id) = todoRowRect;
				if (sKRect7.Contains(pt))
				{
					_weatherTodo.ToggleTodo(id);
					if (_settings.LivingBotEnabled && _weatherTodo.Todos.Any((TodoItem t) => t.Id == id && t.Done))
					{
						_botCompanion.TriggerCelebration();
					}
					Canvas.InvalidateVisual();
					return;
				}
			}
		}
		if (_sm.CurrentSurface == IslandSurface.TrayPanel)
		{
			if (_rectTrayTabNotifs.Contains(pt))
			{
				_trayShowIcons = false;
				Canvas.InvalidateVisual();
				return;
			}
			if (_rectTrayTabIcons.Contains(pt))
			{
				_trayShowIcons = true;
				_trayPanel.CaptureAsync();
				Canvas.InvalidateVisual();
				return;
			}
			if (!_rectTrayPrevPage.IsEmpty && _rectTrayPrevPage.Contains(pt))
			{
				_trayNotifPage = Math.Max(0, _trayNotifPage - 1);
				Canvas.InvalidateVisual();
				return;
			}
			if (!_rectTrayNextPage.IsEmpty && _rectTrayNextPage.Contains(pt))
			{
				_trayNotifPage++;
				Canvas.InvalidateVisual();
				return;
			}
			if (_rectTrayRefresh.Contains(pt))
			{
				if (!_trayShowIcons)
				{
					_notifs.ClearHistory();
					_trayNotifPage = 0;
				}
				else
				{
					_trayPanel.CaptureAsync();
				}
				Canvas.InvalidateVisual();
				return;
			}
			if (!_trayShowIcons)
			{
				foreach (var (sKRect8, item) in _trayNotifRects)
				{
					if (sKRect8.Contains(pt))
					{
						_sm.PushNotification(item, DateTime.UtcNow);
						SyncTargetShape();
						Canvas.InvalidateVisual();
						break;
					}
				}
				return;
			}
			{
				foreach (var (sKRect9, entry) in _trayTileRects)
				{
					if (sKRect9.Contains(pt))
					{
						_trayPanel.ActivateEntry(entry);
						break;
					}
				}
				return;
			}
		}
		if (_sm.CurrentSurface == IslandSurface.NotifCompact)
		{
			_sm.ExpandNotification(DateTime.UtcNow);
			SyncTargetShape();
			return;
		}
		DateTime utcNow = DateTime.UtcNow;
		if ((utcNow - _lastClickAt).TotalMilliseconds < 320.0)
		{
			_sm.ToggleTuck();
			SyncTargetShape();
			_lastClickAt = DateTime.MinValue;
			return;
		}
		_lastClickAt = utcNow;
		if (_sm.CurrentSurface == IslandSurface.MediaPill)
		{
			_sm.OpenPanel(1);
		}
		else
		{
			IslandSurface currentSurface = _sm.CurrentSurface;
			if ((uint)currentSurface <= 1u)
			{
				_sm.OpenPanel(2);
			}
			else
			{
				currentSurface = _sm.CurrentSurface;
				if ((uint)(currentSurface - 10) <= 4u)
				{
					_sm.OpenPanel(0);
				}
			}
		}
		SyncTargetShape();
	}

	private void OnCanvasMouseRightButtonUp(object sender, MouseButtonEventArgs e)
	{
		//IL_0024: Unknown result type (might be due to invalid IL or missing references)
		//IL_0029: Unknown result type (might be due to invalid IL or missing references)
		if (_sm.CurrentSurface == IslandSurface.TrayPanel && _trayShowIcons)
		{
			System.Windows.Point position = e.GetPosition(Canvas);
			SKPoint pt = new SKPoint((float)position.X, (float)position.Y);
			foreach (var (sKRect, entry) in _trayTileRects)
			{
				if (sKRect.Contains(pt))
				{
					e.Handled = true;
					OpenTrayTileContextMenuInNotch(entry);
					return;
				}
			}
		}
		ContextMenu contextMenu = new ContextMenu();
		MenuItem menuItem = new MenuItem
		{
			Header = "Command Bar Cepat (Ctrl+Alt+Space)"
		};
		menuItem.Click += delegate
		{
			OpenCommandBar();
		};
		MenuItem menuItem2 = new MenuItem
		{
			Header = "Auto-Hide Notch (Strip Kecil)",
			IsCheckable = true,
			IsChecked = _settings.NotchAutoHide
		};
		menuItem2.Click += delegate
		{
			_settings.NotchAutoHide = !_settings.NotchAutoHide;
			_settings.Save();
			if (!_settings.NotchAutoHide && _sm.CurrentSurface == IslandSurface.Tucked)
			{
				_sm.Untuck(DateTime.UtcNow);
			}
			else if (_settings.NotchAutoHide)
			{
				_sm.Tuck();
			}
			SyncTargetShape();
			Canvas.InvalidateVisual();
		};
		MenuItem menuItem3 = new MenuItem
		{
			Header = "Panel Tray (Ikon Sistem Windows)"
		};
		menuItem3.Click += delegate
		{
			OpenTrayPanel();
		};
		MenuItem menuItem4 = new MenuItem
		{
			Header = "Karakter Maskot Bot 3D"
		};
		(string, BotMascotStyle)[] array = new(string, BotMascotStyle)[8]
		{
			("Auto Squad (Berubah Otomatis)", BotMascotStyle.AutoSquad),
			("Lavender Music (Headphone)", BotMascotStyle.LavenderMusic),
			("Peach Wizard (Topi Bintang)", BotMascotStyle.PeachWizard),
			("Mint Explorer (Bucket Hat)", BotMascotStyle.MintExplorer),
			("Sky Star (Kacamata Bintang)", BotMascotStyle.SkyStarGlasses),
			("Butter Goggles (Kacamata Pilot)", BotMascotStyle.ButterGoggles),
			("Lilac Beanie (Kupluk Ungu)", BotMascotStyle.LilacBeanie),
			("Classic Fluent Bot", BotMascotStyle.ClassicFluent)
		};
		for (int num = 0; num < array.Length; num++)
		{
			(string, BotMascotStyle) tuple2 = array[num];
			string item = tuple2.Item1;
			BotMascotStyle st = tuple2.Item2;
			MenuItem menuItem5 = new MenuItem
			{
				Header = item,
				IsCheckable = true,
				IsChecked = (_settings.BotMascot == st)
			};
			menuItem5.Click += delegate
			{
				_settings.BotMascot = st;
				_settings.Save();
				_botHappyUntil = DateTime.UtcNow.AddSeconds(1.2);
				Canvas.InvalidateVisual();
			};
			menuItem4.Items.Add(menuItem5);
		}
		MenuItem menuItem6 = new MenuItem
		{
			Header = "Test Push Notif (Chat iPhone)"
		};
		menuItem6.Click += delegate
		{
			_notifs.TriggerSampleNotification();
		};
		MenuItem menuItem7 = new MenuItem
		{
			Header = "Test Push Notif (Umum iPhone)"
		};
		menuItem7.Click += delegate
		{
			_notifs.TriggerSampleNotification(isChat: false);
		};
		MenuItem menuItem8 = new MenuItem
		{
			Header = "Test Kartu Izin Agen AI (Claude Code)"
		};
		menuItem8.Click += delegate
		{
			_agentPipe.SimulateApprovalRequest();
		};
		MenuItem menuItem9 = new MenuItem
		{
			Header = "Test Alert Perangkat & Living Bot"
		};
		MenuItem menuItem10 = new MenuItem
		{
			Header = "Test Bluetooth Terhubung (AirPods Pro)"
		};
		menuItem10.Click += delegate
		{
			_deviceAlerts.SimulateAlert(DeviceAlertKind.BluetoothConnected);
		};
		MenuItem menuItem11 = new MenuItem
		{
			Header = "Test Charger Terpasang (78%)"
		};
		menuItem11.Click += delegate
		{
			_deviceAlerts.SimulateAlert(DeviceAlertKind.ChargerConnected);
		};
		MenuItem menuItem12 = new MenuItem
		{
			Header = "Test Baterai Lemah (18%)"
		};
		menuItem12.Click += delegate
		{
			_deviceAlerts.SimulateAlert(DeviceAlertKind.BatteryLow);
		};
		MenuItem menuItem13 = new MenuItem
		{
			Header = "Test Pengingat Istirahat & Minum"
		};
		menuItem13.Click += delegate
		{
			_deviceAlerts.SimulateAlert(DeviceAlertKind.WellnessReminder);
		};
		MenuItem menuItem14 = new MenuItem
		{
			Header = "Test Selebrasi Bot (Konfeti)"
		};
		menuItem14.Click += delegate
		{
			_sm.Untuck(DateTime.UtcNow);
			_botCompanion.TriggerCelebration(3.5);
			SyncTargetShape();
			Canvas.InvalidateVisual();
		};
		menuItem9.Items.Add(menuItem10);
		menuItem9.Items.Add(menuItem11);
		menuItem9.Items.Add(menuItem12);
		menuItem9.Items.Add(menuItem13);
		menuItem9.Items.Add(menuItem14);
		MenuItem menuItem15 = new MenuItem
		{
			Header = "Telegram: Hubungkan (TDLib)…"
		};
		menuItem15.Click += delegate
		{
			_openTdLogin();
		};
		MenuItem menuItem16 = new MenuItem
		{
			Header = "Pengaturan IslandNative v2…"
		};
		menuItem16.Click += delegate
		{
			_openSettings();
		};
		MenuItem menuItem17 = new MenuItem
		{
			Header = "Keluar"
		};
		menuItem17.Click += delegate
		{
			System.Windows.Application.Current.Shutdown();
		};
		contextMenu.Items.Add(menuItem);
		contextMenu.Items.Add(menuItem3);
		contextMenu.Items.Add(menuItem2);
		contextMenu.Items.Add(menuItem4);
		contextMenu.Items.Add(new Separator());
		contextMenu.Items.Add(menuItem6);
		contextMenu.Items.Add(menuItem7);
		contextMenu.Items.Add(menuItem8);
		contextMenu.Items.Add(menuItem9);
		contextMenu.Items.Add(new Separator());
		contextMenu.Items.Add(menuItem15);
		contextMenu.Items.Add(menuItem16);
		contextMenu.Items.Add(menuItem17);
		contextMenu.IsOpen = true;
	}

	private void OpenTrayTileContextMenuInNotch(TrayIconEntry entry)
	{
		ContextMenu contextMenu = new ContextMenu();
		if (!string.IsNullOrWhiteSpace(entry.Tooltip))
		{
			contextMenu.Items.Add(new MenuItem
			{
				Header = Truncate(entry.Tooltip, 46),
				IsEnabled = false
			});
			contextMenu.Items.Add(new Separator());
		}
		foreach (TrayMenuAction act in _trayPanel.BuildAppContextMenu(entry, _openTdLogin))
		{
			MenuItem menuItem = new MenuItem
			{
				Header = act.Label
			};
			menuItem.Click += delegate
			{
				act.Execute();
			};
			contextMenu.Items.Add(menuItem);
			if (act.IsSeparatorAfter)
			{
				contextMenu.Items.Add(new Separator());
			}
		}
		contextMenu.IsOpen = true;
	}

	private nint WndProc(nint hwnd, int msg, nint wParam, nint lParam, ref bool handled)
	{
		switch (msg)
		{
		case 786:
			switch (((IntPtr)wParam).ToInt32())
			{
			case 9001:
				_toggleTaskbar();
				break;
			case 9003:
				System.Windows.Application.Current.Shutdown();
				break;
			case 9004:
				OpenCommandBar();
				break;
			}
			handled = true;
			return IntPtr.Zero;
		case 132:
		{
			short num = (short)(((IntPtr)lParam).ToInt64() & 0xFFFF);
			int num2 = (short)((((IntPtr)lParam).ToInt64() >> 16) & 0xFFFF);
			DpiScale dpi = VisualTreeHelper.GetDpi(this);
			float x = (float)((double)num / dpi.DpiScaleX - base.Left);
			float y = (float)((double)num2 / dpi.DpiScaleY - base.Top);
			if (!IsPointInsideIsland(x, y, _rectMainPill, _rectSplitPill))
			{
				handled = true;
				return -1;
			}
			break;
		}
		}
		return IntPtr.Zero;
	}

	public static bool ShouldWakeFromTopEdge(double cursorXDip, double cursorYDip, double screenLeftDip, double screenWidthDip, bool isLeftMouseDown)
	{
		if (isLeftMouseDown)
		{
			return false;
		}
		if (cursorYDip > 1.5)
		{
			return false;
		}
		double centerX = screenLeftDip + screenWidthDip / 2.0;
		return Math.Abs(cursorXDip - centerX) <= 120.0;
	}

	public static bool ShouldAutoTuckOnCursorAway(
		IslandSurface surface,
		bool notchAutoHide,
		bool isTypingOrCommandBar,
		double cursorXDip,
		double cursorYDip,
		double windowLeftDip,
		SKRect mainPill,
		SKRect splitPill)
	{
		if (!notchAutoHide || isTypingOrCommandBar)
		{
			return false;
		}
		switch (surface)
		{
		case IslandSurface.Tucked:
		case IslandSurface.NotifExpanded:
		case IslandSurface.NotifCompact:
		case IslandSurface.AgentApproval:
		case IslandSurface.DeviceAlert:
		case IslandSurface.SystemHud:
		case IslandSurface.CommandBar:
			return false;
		}
		if (mainPill.IsEmpty)
		{
			return false;
		}
		double rightEdge = splitPill.IsEmpty ? mainPill.Right : Math.Max(mainPill.Right, splitPill.Right);
		double leftBound = windowLeftDip + mainPill.Left - 10.0;
		double rightBound = windowLeftDip + rightEdge + 10.0;
		double bottomBound = mainPill.Bottom + 10.0;
		bool insideZone = cursorXDip >= leftBound && cursorXDip <= rightBound && cursorYDip <= bottomBound;
		return !insideZone;
	}

	public static bool IsPointInsideIsland(float x, float y, SKRect mainPill, SKRect splitPill)
	{
		if (mainPill.Height <= 5.5f)
		{
			return false;
		}
		float num = ((mainPill.Height <= 14f) ? 10f : 4f);
		if (SKRect.Inflate(mainPill, num, num).Contains(x, y))
		{
			return true;
		}
		if (!splitPill.IsEmpty && SKRect.Inflate(splitPill, 4f, 4f).Contains(x, y))
		{
			return true;
		}
		return false;
	}

	private void OnInlineReplyClick(object sender, MouseButtonEventArgs e)
	{
		nint handle = new WindowInteropHelper(this).Handle;
		if (handle != IntPtr.Zero)
		{
			Win32Interop.SetNoActivate(handle, noActivate: false);
		}
		Activate();
		InlineReplyBox.Focus();
	}

	private void OnInlineReplyTextChanged(object sender, TextChangedEventArgs e)
	{
		InlineReplyPlaceholder.Visibility = ((!string.IsNullOrEmpty(InlineReplyBox.Text)) ? Visibility.Collapsed : Visibility.Visible);
	}

	private void OnInlineReplyLostFocus(object sender, RoutedEventArgs e)
	{
		nint handle = new WindowInteropHelper(this).Handle;
		if (handle != IntPtr.Zero)
		{
			Win32Interop.SetNoActivate(handle, noActivate: true);
		}
	}

	private void OnInlineReplyKeyDown(object sender, System.Windows.Input.KeyEventArgs e)
	{
		//IL_0001: Unknown result type (might be due to invalid IL or missing references)
		//IL_0007: Invalid comparison between Unknown and I4
		//IL_0023: Unknown result type (might be due to invalid IL or missing references)
		//IL_002a: Invalid comparison between Unknown and I4
		if ((int)e.Key == 6)
		{
			SendQuickReply(InlineReplyBox.Text);
			e.Handled = true;
		}
		else if ((int)e.Key == 13)
		{
			_sm.DismissNotification();
			SyncTargetShape();
		}
	}

	private void OnInlineSendClick(object sender, RoutedEventArgs e)
	{
		SendQuickReply(InlineReplyBox.Text);
	}

	private void OnCommandBarClick(object sender, MouseButtonEventArgs e)
	{
		nint handle = new WindowInteropHelper(this).Handle;
		if (handle != IntPtr.Zero)
		{
			Win32Interop.SetNoActivate(handle, noActivate: false);
		}
		Activate();
		CommandBarBox.Focus();
	}

	private void OnCommandBarTextChanged(object sender, TextChangedEventArgs e)
	{
		CommandBarPlaceholder.Visibility = ((!string.IsNullOrEmpty(CommandBarBox.Text)) ? Visibility.Collapsed : Visibility.Visible);
		_commandSelectedIndex = 0;
		RefreshCommandResults(CommandBarBox.Text);
		Canvas.InvalidateVisual();
	}

	private void OnCommandBarLostFocus(object sender, RoutedEventArgs e)
	{
		nint handle = new WindowInteropHelper(this).Handle;
		if (handle != IntPtr.Zero)
		{
			Win32Interop.SetNoActivate(handle, noActivate: true);
		}
	}

	private void OnCommandBarKeyDown(object sender, System.Windows.Input.KeyEventArgs e)
	{
		//IL_0001: Unknown result type (might be due to invalid IL or missing references)
		//IL_0008: Invalid comparison between Unknown and I4
		//IL_0046: Unknown result type (might be due to invalid IL or missing references)
		//IL_004d: Invalid comparison between Unknown and I4
		//IL_0097: Unknown result type (might be due to invalid IL or missing references)
		//IL_009d: Invalid comparison between Unknown and I4
		//IL_00e0: Unknown result type (might be due to invalid IL or missing references)
		//IL_00e7: Invalid comparison between Unknown and I4
		if ((int)e.Key == 26 && _commandResults.Count > 0)
		{
			_commandSelectedIndex = (_commandSelectedIndex + 1) % _commandResults.Count;
			Canvas.InvalidateVisual();
			e.Handled = true;
		}
		else if ((int)e.Key == 24 && _commandResults.Count > 0)
		{
			_commandSelectedIndex = (_commandSelectedIndex - 1 + _commandResults.Count) % _commandResults.Count;
			Canvas.InvalidateVisual();
			e.Handled = true;
		}
		else if ((int)e.Key == 6 && _commandResults.Count > 0)
		{
			ExecuteCommandResult(_commandResults[Math.Clamp(_commandSelectedIndex, 0, _commandResults.Count - 1)]);
			e.Handled = true;
		}
		else if ((int)e.Key == 13)
		{
			_sm.CloseCommandBar();
			SyncTargetShape();
			Canvas.InvalidateVisual();
			e.Handled = true;
		}
	}

	private void ExecuteCommandResult(CommandResult cmd)
	{
		_sm.CloseCommandBar();
		SyncTargetShape();
		switch (cmd.Kind)
		{
		case CommandKind.CopyMath:
			try
			{
				System.Windows.Clipboard.SetText(cmd.Payload);
			}
			catch
			{
			}
			_sm.PushNotification(new NotificationItem(Guid.NewGuid().ToString("N"), "Command Bar", "Hasil Disalin", cmd.Title + " telah disalin ke clipboard.", DateTime.Now, IsChat: false, "#34D399", 0L), DateTime.UtcNow);
			SyncTargetShape();
			break;
		case CommandKind.AddTodo:
			_weatherTodo.AddTodo(cmd.Payload);
			_sm.OpenPanel(5);
			SyncTargetShape();
			break;
		case CommandKind.SetVolume:
		{
			if (int.TryParse(cmd.Payload, out var result2))
			{
				_systemHud.SetVolumePercent(result2);
			}
			break;
		}
		case CommandKind.ToggleMute:
			_systemHud.ToggleMute();
			break;
		case CommandKind.OpenPanel:
		{
			if (int.TryParse(cmd.Payload, out var result))
			{
				_sm.OpenPanel(result);
				if (result == 6)
				{
					_trayShowIcons = false;
					_trayPanel.CaptureAsync();
				}
				SyncTargetShape();
			}
			break;
		}
		case CommandKind.LaunchApp:
		{
			DockAppItem dockAppItem = _windowTracker.Snapshot(_settings.DockPins).FirstOrDefault((DockAppItem a) => a.ExePath.Equals(cmd.Payload, StringComparison.OrdinalIgnoreCase));
			if (dockAppItem != null)
			{
				WindowTrackerService.FocusOrLaunch(dockAppItem);
			}
			else
			{
				AppLauncher.Launch(cmd.Payload);
			}
			break;
		}
		case CommandKind.RunSystemAction:
			if (cmd.Payload == "snip")
			{
				try
				{
					Process.Start(new ProcessStartInfo("ms-screenclip:")
					{
						UseShellExecute = true
					});
				}
				catch
				{
				}
			}
			else if (cmd.Payload == "mic")
			{
				_privacy.ToggleMicMute();
			}
			else if (cmd.Payload == "taskbar")
			{
				_toggleTaskbar();
			}
			else if (cmd.Payload == "settings")
			{
				_openSettings();
			}
			break;
		case CommandKind.WebSearch:
			try
			{
				Process.Start(new ProcessStartInfo("https://www.google.com/search?q=" + Uri.EscapeDataString(cmd.Payload))
				{
					UseShellExecute = true
				});
			}
			catch
			{
			}
			break;
		}
		Canvas.InvalidateVisual();
	}

	private void SendQuickReply(string text)
	{
		if (string.IsNullOrWhiteSpace(text))
		{
			return;
		}
		NotificationItem activeNotification = _sm.ActiveNotification;
		long chatId = activeNotification?.ChatId ?? 0;
		string sender = activeNotification?.Sender ?? "";
		string clean = text.Trim();
		InlineReplyBox.Clear();
		_sm.DismissNotification();
		SyncTargetShape();
		Task.Run(async delegate
		{
			bool sent = false;
			string via = "";
			if (chatId != 0L && _tdLib.IsReady)
			{
				sent = await _tdLib.SendTextAsync(chatId, clean);
				via = "TDLib";
			}
			if (!sent)
			{
				sent = await _tgUia.TrySendReplyAsync(sender, clean);
				via = "Telegram UIA";
			}
			((DispatcherObject)this).Dispatcher.BeginInvoke((Delegate)(Action)delegate
			{
				string message = (sent ? $"Balasan terkirim ke {sender} via {via} ✓" : "Gagal kirim — buka menu Telegram: Hubungkan (TDLib) atau pastikan Telegram Desktop terbuka");
				_sm.PushNotification(new NotificationItem("reply_status_" + Guid.NewGuid().ToString("N").Substring(0, 6), "Telegram", sent ? "Terkirim" : "Balasan Gagal", message, DateTime.Now, IsChat: false, sent ? "#34D399" : "#F59E0B", 0L), DateTime.UtcNow);
				SyncTargetShape();
				Canvas.InvalidateVisual();
			}, Array.Empty<object>());
		});
	}

	private static void DrawText(SKCanvas canvas, string text, float x, float y, float size, SKColor color, bool bold = false)
	{
		using SKTypeface typeface = SKTypeface.FromFamilyName("Segoe UI", bold ? SKFontStyle.Bold : SKFontStyle.Normal);
		using SKFont font = new SKFont(typeface, size);
		using SKPaint paint = new SKPaint
		{
			Color = color,
			IsAntialias = true
		};
		canvas.DrawText(text, x, y, SKTextAlign.Left, font, paint);
	}

	private static SKColor ParseColor(string hex, byte? overrideAlpha = null)
	{
		SKColor color;
		SKColor result = (SKColor.TryParse(hex, out color) ? color : new SKColor(33, 38, 51));
		if (!overrideAlpha.HasValue)
		{
			return result;
		}
		return result.WithAlpha(overrideAlpha.Value);
	}

	private static string Truncate(string s, int max)
	{
		if (!string.IsNullOrEmpty(s))
		{
			if (s.Length > max)
			{
				return s.Substring(0, max - 1) + "…";
			}
			return s;
		}
		return "";
	}

	[DebuggerNonUserCode]
	[GeneratedCode("PresentationBuildTasks", "9.0.23.0")]
	public void InitializeComponent()
	{
		if (!_contentLoaded)
		{
			_contentLoaded = true;
			Uri resourceLocator = new Uri("/IslandNative;component/views/notchwindow.xaml", UriKind.Relative);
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
			((NotchWindow)target).Drop += OnNotchDrop;
			((NotchWindow)target).DragEnter += OnNotchDragEnter;
			break;
		case 2:
			RootGrid = (Grid)target;
			break;
		case 3:
			Canvas = (SKElement)target;
			Canvas.PaintSurface += OnPaintSurface;
			Canvas.MouseEnter += OnCanvasMouseEnter;
			Canvas.MouseLeave += OnCanvasMouseLeave;
			Canvas.MouseLeftButtonDown += OnCanvasMouseLeftButtonDown;
			Canvas.MouseRightButtonUp += OnCanvasMouseRightButtonUp;
			Canvas.MouseWheel += OnCanvasMouseWheel;
			break;
		case 4:
			InlineReplyHost = (Border)target;
			break;
		case 5:
			InlineReplyPlaceholder = (TextBlock)target;
			break;
		case 6:
			InlineReplyBox = (System.Windows.Controls.TextBox)target;
			InlineReplyBox.PreviewMouseLeftButtonDown += OnInlineReplyClick;
			InlineReplyBox.TextChanged += OnInlineReplyTextChanged;
			InlineReplyBox.LostFocus += OnInlineReplyLostFocus;
			InlineReplyBox.KeyDown += OnInlineReplyKeyDown;
			break;
		case 7:
			InlineSendBtn = (System.Windows.Controls.Button)target;
			InlineSendBtn.Click += OnInlineSendClick;
			break;
		case 8:
			CommandBarHost = (Border)target;
			break;
		case 9:
			CommandBarPlaceholder = (TextBlock)target;
			break;
		case 10:
			CommandBarBox = (System.Windows.Controls.TextBox)target;
			CommandBarBox.PreviewMouseLeftButtonDown += OnCommandBarClick;
			CommandBarBox.TextChanged += OnCommandBarTextChanged;
			CommandBarBox.LostFocus += OnCommandBarLostFocus;
			CommandBarBox.KeyDown += OnCommandBarKeyDown;
			break;
		default:
			_contentLoaded = true;
			break;
		}
	}
}
