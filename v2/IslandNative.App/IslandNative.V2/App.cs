using System;
using System.CodeDom.Compiler;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Threading;
using System.Windows;
using System.Windows.Forms;
using System.Windows.Threading;
using IslandNative.V2.Core;
using IslandNative.V2.Services;
using IslandNative.V2.Views;

namespace IslandNative.V2;

public class App : System.Windows.Application
{
	private Mutex? _singleInstanceMutex;

	private NotifyIcon? _trayIcon;

	private TaskbarManager? _taskbar;

	private MediaService? _media;

	private AudioFftService? _fft;

	private NotificationService? _notifs;

	private HardwareService? _hardware;

	private WindowTrackerService? _windows;

	private TdLibService? _tdLib;

	private TelegramUiaService? _tgUia;

	private LyricsService? _lyrics;

	private AgentPipeService? _agentPipe;

	private ShelfClipboardService? _shelf;

	private SystemHudService? _systemHud;

	private WeatherTodoService? _weatherTodo;

	private BotCompanionService? _botCompanion;

	private DeviceAlertService? _deviceAlerts;

	private PrivacyMonitorService? _privacy;

	private LocalShareService? _localShare;

	private NotchWindow? _notch;

	private DockWindow? _dock;

	private SettingsWindow? _settingsWindow;

	private TdLoginWindow? _tdLoginWindow;

	private bool _contentLoaded;

	public AppSettings Settings { get; private set; } = new AppSettings();

	protected override async void OnStartup(StartupEventArgs e)
	{
		base.OnStartup(e);
		_singleInstanceMutex = new Mutex(initiallyOwned: true, "IslandNative.V2.SingleInstance." + Environment.UserName, out var createdNew);
		if (!createdNew)
		{
			Shutdown();
			return;
		}
		base.DispatcherUnhandledException += (DispatcherUnhandledExceptionEventHandler)delegate(object _, DispatcherUnhandledExceptionEventArgs args)
		{
			LogAppError("DispatcherUnhandledException", args.Exception);
			_taskbar?.Restore();
			args.Handled = true;
		};
		AppDomain.CurrentDomain.UnhandledException += delegate(object _, UnhandledExceptionEventArgs args)
		{
			if (args.ExceptionObject is Exception ex)
			{
				LogAppError("UnhandledException", ex);
			}
			_taskbar?.Restore();
		};
		LogAppInfo($"OnStartup pid={Environment.ProcessId} dataDir={AppSettings.DataDir} args={string.Join(" ", e.Args)}");
		Settings = AppSettings.Load();
		_taskbar = new TaskbarManager();
		_media = new MediaService();
		_fft = new AudioFftService();
		_notifs = new NotificationService();
		_hardware = new HardwareService();
		_windows = new WindowTrackerService();
		_tdLib = new TdLibService();
		_tgUia = new TelegramUiaService(() => _tdLib.IsReady);
		_lyrics = new LyricsService();
		_agentPipe = new AgentPipeService();
		_shelf = new ShelfClipboardService();
		_systemHud = new SystemHudService();
		_weatherTodo = new WeatherTodoService();
		_botCompanion = new BotCompanionService();
		_deviceAlerts = new DeviceAlertService();
		_privacy = new PrivacyMonitorService();
		_localShare = new LocalShareService();
		_weatherTodo.RefreshWeatherAsync();
		if (Settings.AudioFftEnabled)
		{
			_fft.Start();
		}
		if (Settings.ReplaceTaskbar)
		{
			_taskbar.SetHidden(hide: true);
		}
		if (!e.Args.Any((string a) => a.Equals("--no-tdlib", StringComparison.OrdinalIgnoreCase)))
		{
			StartupManager.SetEnabled(Settings.StartWithWindows);
			_tdLib.StartFromLegacyConfig();
		}
		_agentPipe.Start();
		_notch = new NotchWindow(Settings, _media, _fft, _notifs, _hardware, _tdLib, _tgUia, _lyrics, _agentPipe, _shelf, OpenSettings, OpenTdLogin, ToggleTaskbar, ToggleNotch, _systemHud, _weatherTodo, _windows, _botCompanion, _deviceAlerts, _privacy, _localShare);
		_dock = new DockWindow(Settings, _windows, _hardware, OpenSettings, delegate
		{
			_taskbar?.EnforceHiddenIfNeeded();
		});
		if (Settings.NotchVisible)
		{
			_notch.Show();
		}
		if (Settings.DockVisible)
		{
			_dock.Show();
		}
		SetupTrayIcon();
		await _media.StartAsync();
		if (e.Args.Any((string a) => a.Equals("--test-notif", StringComparison.OrdinalIgnoreCase)))
		{
			_notifs.TriggerSampleNotification();
		}
	}

	private void SetupTrayIcon()
	{
		ContextMenuStrip contextMenuStrip = new ContextMenuStrip();
		contextMenuStrip.Items.Add("Test Push Notif (Chat iPhone Style)", null, delegate
		{
			_notifs?.TriggerSampleNotification();
		});
		contextMenuStrip.Items.Add("Test Push Notif (Umum iPhone Style)", null, delegate
		{
			_notifs?.TriggerSampleNotification(isChat: false);
		});
		contextMenuStrip.Items.Add("Test Kartu Izin Agen AI (Claude Code)", null, delegate
		{
			_agentPipe?.SimulateApprovalRequest();
		});
		contextMenuStrip.Items.Add(new ToolStripSeparator());
		contextMenuStrip.Items.Add("Tampilkan / Sembunyikan Notch", null, delegate
		{
			ToggleNotch();
		});
		contextMenuStrip.Items.Add("Tampilkan / Sembunyikan Dock", null, delegate
		{
			ToggleDock();
		});
		contextMenuStrip.Items.Add("Panel Tray (Ikon Sistem Windows)", null, delegate
		{
			_notch?.OpenTrayPanel();
		});
		contextMenuStrip.Items.Add("Command Bar Cepat (Ctrl+Alt+Space)", null, delegate
		{
			_notch?.OpenCommandBar();
		});
		contextMenuStrip.Items.Add("Telegram: Hubungkan (TDLib)…", null, delegate
		{
			OpenTdLogin();
		});
		contextMenuStrip.Items.Add("Pengaturan IslandNative v2…", null, delegate
		{
			OpenSettings();
		});
		contextMenuStrip.Items.Add(new ToolStripSeparator());
		contextMenuStrip.Items.Add("Keluar", null, delegate
		{
			Shutdown();
		});
		_trayIcon = new NotifyIcon
		{
			Icon = SystemIcons.Application,
			Text = "IslandNative v2 (Fluent Mica)",
			ContextMenuStrip = contextMenuStrip,
			Visible = true
		};
		_trayIcon.DoubleClick += delegate
		{
			OpenSettings();
		};
	}

	private void ToggleNotch()
	{
		if (_notch != null)
		{
			Settings.NotchVisible = !Settings.NotchVisible;
			if (Settings.NotchVisible)
			{
				_notch.Show();
			}
			else
			{
				_notch.Hide();
			}
		}
	}

	private void ToggleDock()
	{
		if (_dock != null)
		{
			Settings.DockVisible = !Settings.DockVisible;
			if (Settings.DockVisible)
			{
				_dock.Show();
			}
			else
			{
				_dock.Hide();
			}
		}
	}

	private void ToggleTaskbar()
	{
		Settings.ReplaceTaskbar = !Settings.ReplaceTaskbar;
		ApplySettingsLive();
	}

	public void OpenTdLogin()
	{
		if (_tdLib == null)
		{
			return;
		}
		((DispatcherObject)this).Dispatcher.Invoke((Action)delegate
		{
			if (_tdLoginWindow != null && _tdLoginWindow.IsLoaded)
			{
				_tdLoginWindow.Activate();
			}
			else
			{
				_tdLoginWindow = new TdLoginWindow(_tdLib);
				_tdLoginWindow.Closed += delegate
				{
					_tdLoginWindow = null;
				};
				_tdLoginWindow.Show();
			}
		});
	}

	public void ApplySettingsLive()
	{
		if (Settings.AudioFftEnabled)
		{
			_fft?.Start();
		}
		else
		{
			_fft?.Stop();
		}
		_taskbar?.SetHidden(Settings.ReplaceTaskbar);
		StartupManager.SetEnabled(Settings.StartWithWindows);
		if (_notch != null)
		{
			if (Settings.NotchVisible)
			{
				_notch.Show();
			}
			else
			{
				_notch.Hide();
			}
			_notch.RefreshThemeAndLayout();
		}
		if (_dock != null)
		{
			if (Settings.DockVisible)
			{
				_dock.Show();
			}
			else
			{
				_dock.Hide();
			}
			_dock.RefreshThemeAndLayout();
		}
	}

	public void OpenSettings()
	{
		((DispatcherObject)this).Dispatcher.Invoke((Action)delegate
		{
			if (_settingsWindow != null && _settingsWindow.IsLoaded)
			{
				_settingsWindow.Activate();
			}
			else
			{
				_settingsWindow = new SettingsWindow(Settings, ApplySettingsLive, delegate(bool isChat)
				{
					_notifs?.TriggerSampleNotification(isChat);
				}, OpenTdLogin);
				_settingsWindow.Closed += delegate
				{
					_settingsWindow = null;
				};
				_settingsWindow.Show();
			}
		});
	}

	public static void LogAppInfo(string msg)
	{
		try
		{
			Directory.CreateDirectory(AppSettings.DataDir);
			File.AppendAllText(Path.Combine(AppSettings.DataDir, "v2-app.log"), $"{DateTime.Now:HH:mm:ss} [INFO] {msg}{Environment.NewLine}");
		}
		catch
		{
		}
	}

	public static void LogAppError(string context, Exception ex)
	{
		try
		{
			Directory.CreateDirectory(AppSettings.DataDir);
			File.AppendAllText(Path.Combine(AppSettings.DataDir, "v2-app.log"), $"{DateTime.Now:HH:mm:ss} [ERR] {context}: {ex}{Environment.NewLine}");
		}
		catch
		{
		}
	}

	protected override void OnExit(ExitEventArgs e)
	{
		_trayIcon?.Dispose();
		_taskbar?.Dispose();
		_tgUia?.Dispose();
		_tdLib?.Dispose();
		_agentPipe?.Dispose();
		_media?.Dispose();
		_fft?.Dispose();
		_notifs?.Dispose();
		_hardware?.Dispose();
		_systemHud?.Dispose();
		_deviceAlerts?.Dispose();
		_privacy?.Dispose();
		_localShare?.Dispose();
		_singleInstanceMutex?.Dispose();
		base.OnExit(e);
	}

	[DebuggerNonUserCode]
	[GeneratedCode("PresentationBuildTasks", "9.0.23.0")]
	public void InitializeComponent()
	{
		if (!_contentLoaded)
		{
			_contentLoaded = true;
			Uri resourceLocator = new Uri("/IslandNative;component/app.xaml", UriKind.Relative);
			System.Windows.Application.LoadComponent(this, resourceLocator);
		}
	}

	[STAThread]
	[DebuggerNonUserCode]
	[GeneratedCode("PresentationBuildTasks", "9.0.23.0")]
	public static void Main()
	{
		App app = new App();
		app.InitializeComponent();
		app.Run();
	}
}
