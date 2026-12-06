using System;
using System.CodeDom.Compiler;
using System.ComponentModel;
using System.Diagnostics;
using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using IslandNative.V2.Core;
using Wpf.Ui.Controls;

namespace IslandNative.V2.Views;

public class SettingsWindow : FluentWindow, IComponentConnector
{
	private readonly AppSettings _settings;

	private readonly Action _onApplyLive;

	private readonly Action<bool> _onTestNotif;

	private readonly Action? _onOpenTdLogin;

	private readonly string _originalJson;

	private bool _saved;

	private bool _loading = true;

	internal ComboBox ThemeCombo;

	internal ComboBox PlacementCombo;

	internal ToggleSwitch CompactPhaseToggle;

	internal ToggleSwitch SplitActivityToggle;

	internal System.Windows.Controls.TextBlock SpringSpeedLabel;

	internal Slider SpringSlider;

	internal ToggleSwitch FftToggle;

	internal ComboBox BotMascotCombo;

	internal ToggleSwitch NotchAutoHideToggle;

	internal ToggleSwitch LivingBotToggle;

	internal ToggleSwitch WellnessReminderToggle;

	internal ToggleSwitch DeviceAlertsToggle;

	internal ToggleSwitch BotOnlyToggle;

	internal ToggleSwitch FullscreenToggle;

	internal ComboBox DockBehaviorCombo;

	internal ToggleSwitch ReplaceTaskbarToggle;

	internal ToggleSwitch StartWithWindowsToggle;

	internal ToggleSwitch SfxToggle;

	internal ToggleSwitch LyricsToggle;

	private bool _contentLoaded;

	public SettingsWindow(AppSettings settings, Action onApplyLive, Action<bool> onTestNotif, Action? onOpenTdLogin = null)
	{
		InitializeComponent();
		_settings = settings;
		_onApplyLive = onApplyLive;
		_onTestNotif = onTestNotif;
		_onOpenTdLogin = onOpenTdLogin;
		_originalJson = JsonSerializer.Serialize(settings);
		LoadControlsFromSettings();
		_loading = false;
		base.Closed += delegate
		{
			if (!_saved)
			{
				RestoreOriginal();
			}
		};
	}

	private void RestoreOriginal()
	{
		try
		{
			AppSettings appSettings = JsonSerializer.Deserialize<AppSettings>(_originalJson);
			if (appSettings != null)
			{
				_settings.VisualStyle = appSettings.VisualStyle;
				_settings.NotchStyle = appSettings.NotchStyle;
				_settings.AccentHex = appSettings.AccentHex;
				_settings.IphoneNotifCompactPhase = appSettings.IphoneNotifCompactPhase;
				_settings.SplitLiveActivityEnabled = appSettings.SplitLiveActivityEnabled;
				_settings.AudioFftEnabled = appSettings.AudioFftEnabled;
				_settings.NotchAutoHide = appSettings.NotchAutoHide;
				_settings.BotOnlyIdle = appSettings.BotOnlyIdle;
				_settings.BotMascot = appSettings.BotMascot;
				_settings.LivingBotEnabled = appSettings.LivingBotEnabled;
				_settings.WellnessReminderEnabled = appSettings.WellnessReminderEnabled;
				_settings.DeviceAlertsEnabled = appSettings.DeviceAlertsEnabled;
				_settings.AutoHideFullscreen = appSettings.AutoHideFullscreen;
				_settings.ReplaceTaskbar = appSettings.ReplaceTaskbar;
				_settings.DockBehavior = appSettings.DockBehavior;
				_settings.StartWithWindows = appSettings.StartWithWindows;
				_settings.SfxEnabled = appSettings.SfxEnabled;
				_settings.LyricsEnabled = appSettings.LyricsEnabled;
				_settings.SpringSpeed = appSettings.SpringSpeed;
				_onApplyLive();
			}
		}
		catch
		{
		}
	}

	private void LoadControlsFromSettings()
	{
		_loading = true;
		ComboBox themeCombo = ThemeCombo;
		themeCombo.SelectedIndex = _settings.VisualStyle switch
		{
			VisualThemeStyle.ObsidianGlass => 1, 
			VisualThemeStyle.PrecisionTelemetry => 2, 
			_ => 0, 
		};
		PlacementCombo.SelectedIndex = ((_settings.NotchStyle == NotchPlacementStyle.Attached) ? 1 : 0);
		themeCombo = DockBehaviorCombo;
		themeCombo.SelectedIndex = _settings.DockBehavior switch
		{
			DockBehaviorMode.Fixed => 0, 
			DockBehaviorMode.Peek => 2, 
			_ => 1, 
		};
		themeCombo = BotMascotCombo;
		themeCombo.SelectedIndex = _settings.BotMascot switch
		{
			BotMascotStyle.LavenderMusic => 1, 
			BotMascotStyle.PeachWizard => 2, 
			BotMascotStyle.MintExplorer => 3, 
			BotMascotStyle.SkyStarGlasses => 4, 
			BotMascotStyle.ButterGoggles => 5, 
			BotMascotStyle.LilacBeanie => 6, 
			BotMascotStyle.ClassicFluent => 7, 
			_ => 0, 
		};
		CompactPhaseToggle.IsChecked = _settings.IphoneNotifCompactPhase;
		SplitActivityToggle.IsChecked = _settings.SplitLiveActivityEnabled;
		FftToggle.IsChecked = _settings.AudioFftEnabled;
		NotchAutoHideToggle.IsChecked = _settings.NotchAutoHide;
		LivingBotToggle.IsChecked = _settings.LivingBotEnabled;
		WellnessReminderToggle.IsChecked = _settings.WellnessReminderEnabled;
		DeviceAlertsToggle.IsChecked = _settings.DeviceAlertsEnabled;
		BotOnlyToggle.IsChecked = _settings.BotOnlyIdle;
		FullscreenToggle.IsChecked = _settings.AutoHideFullscreen;
		ReplaceTaskbarToggle.IsChecked = _settings.ReplaceTaskbar;
		StartWithWindowsToggle.IsChecked = _settings.StartWithWindows;
		SfxToggle.IsChecked = _settings.SfxEnabled;
		LyricsToggle.IsChecked = _settings.LyricsEnabled;
		SpringSlider.Value = _settings.SpringSpeed;
		SpringSpeedLabel.Text = $"Kecepatan Animasi Pegas ({_settings.SpringSpeed:0.0}x)";
		_loading = false;
	}

	private void OnSettingChanged(object sender, RoutedEventArgs e)
	{
		if (!_loading)
		{
			if (ThemeCombo.SelectedItem is ComboBoxItem { Tag: var tag } && Enum.TryParse<VisualThemeStyle>(tag?.ToString(), out var result))
			{
				_settings.VisualStyle = result;
			}
			if (PlacementCombo.SelectedItem is ComboBoxItem { Tag: var tag2 } && Enum.TryParse<NotchPlacementStyle>(tag2?.ToString(), out var result2))
			{
				_settings.NotchStyle = result2;
			}
			if (DockBehaviorCombo.SelectedItem is ComboBoxItem { Tag: var tag3 } && Enum.TryParse<DockBehaviorMode>(tag3?.ToString(), out var result3))
			{
				_settings.DockBehavior = result3;
			}
			if (BotMascotCombo.SelectedItem is ComboBoxItem { Tag: var tag4 } && Enum.TryParse<BotMascotStyle>(tag4?.ToString(), out var result4))
			{
				_settings.BotMascot = result4;
			}
			_settings.IphoneNotifCompactPhase = CompactPhaseToggle.IsChecked == true;
			_settings.SplitLiveActivityEnabled = SplitActivityToggle.IsChecked == true;
			_settings.AudioFftEnabled = FftToggle.IsChecked == true;
			_settings.NotchAutoHide = NotchAutoHideToggle.IsChecked == true;
			_settings.LivingBotEnabled = LivingBotToggle.IsChecked == true;
			_settings.WellnessReminderEnabled = WellnessReminderToggle.IsChecked == true;
			_settings.DeviceAlertsEnabled = DeviceAlertsToggle.IsChecked == true;
			_settings.BotOnlyIdle = BotOnlyToggle.IsChecked == true;
			_settings.AutoHideFullscreen = FullscreenToggle.IsChecked == true;
			_settings.ReplaceTaskbar = ReplaceTaskbarToggle.IsChecked == true;
			_settings.StartWithWindows = StartWithWindowsToggle.IsChecked == true;
			_settings.SfxEnabled = SfxToggle.IsChecked == true;
			_settings.LyricsEnabled = LyricsToggle.IsChecked == true;
			_settings.SpringSpeed = Math.Round(SpringSlider.Value, 1);
			SpringSpeedLabel.Text = $"Kecepatan Animasi Pegas ({_settings.SpringSpeed:0.0}x)";
			_onApplyLive();
		}
	}

	private void OnAccentClick(object sender, RoutedEventArgs e)
	{
		if (sender is System.Windows.Controls.Button { Tag: string tag })
		{
			_settings.AccentHex = tag;
			_onApplyLive();
		}
	}

	private void OnTestChatClick(object sender, RoutedEventArgs e)
	{
		_onTestNotif(obj: true);
	}

	private void OnTestGeneralClick(object sender, RoutedEventArgs e)
	{
		_onTestNotif(obj: false);
	}

	private void OnOpenTdLoginClick(object sender, RoutedEventArgs e)
	{
		_onOpenTdLogin?.Invoke();
	}

	private void OnResetClick(object sender, RoutedEventArgs e)
	{
		_settings.VisualStyle = VisualThemeStyle.FluentMica;
		_settings.NotchStyle = NotchPlacementStyle.Floating;
		_settings.AccentHex = "#60A5FA";
		_settings.IphoneNotifCompactPhase = true;
		_settings.SplitLiveActivityEnabled = true;
		_settings.AudioFftEnabled = true;
		_settings.NotchAutoHide = true;
		_settings.LivingBotEnabled = true;
		_settings.WellnessReminderEnabled = true;
		_settings.DeviceAlertsEnabled = true;
		_settings.BotOnlyIdle = false;
		_settings.BotMascot = BotMascotStyle.AutoSquad;
		_settings.AutoHideFullscreen = true;
		_settings.ReplaceTaskbar = false;
		_settings.DockBehavior = DockBehaviorMode.AutoHide;
		_settings.StartWithWindows = true;
		_settings.SfxEnabled = true;
		_settings.LyricsEnabled = true;
		_settings.SpringSpeed = 1.0;
		LoadControlsFromSettings();
		_onApplyLive();
	}

	private void OnSaveClick(object sender, RoutedEventArgs e)
	{
		_saved = true;
		_settings.Save();
		Close();
	}

	private void OnCloseClick(object sender, RoutedEventArgs e)
	{
		Close();
	}

	[DebuggerNonUserCode]
	[GeneratedCode("PresentationBuildTasks", "9.0.23.0")]
	public void InitializeComponent()
	{
		if (!_contentLoaded)
		{
			_contentLoaded = true;
			Uri resourceLocator = new Uri("/IslandNative;component/views/settingswindow.xaml", UriKind.Relative);
			Application.LoadComponent(this, resourceLocator);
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
			((Wpf.Ui.Controls.Button)target).Click += OnTestChatClick;
			break;
		case 2:
			((Wpf.Ui.Controls.Button)target).Click += OnTestGeneralClick;
			break;
		case 3:
			ThemeCombo = (ComboBox)target;
			ThemeCombo.SelectionChanged += OnSettingChanged;
			break;
		case 4:
			PlacementCombo = (ComboBox)target;
			PlacementCombo.SelectionChanged += OnSettingChanged;
			break;
		case 5:
			((System.Windows.Controls.Button)target).Click += OnAccentClick;
			break;
		case 6:
			((System.Windows.Controls.Button)target).Click += OnAccentClick;
			break;
		case 7:
			((System.Windows.Controls.Button)target).Click += OnAccentClick;
			break;
		case 8:
			((System.Windows.Controls.Button)target).Click += OnAccentClick;
			break;
		case 9:
			((System.Windows.Controls.Button)target).Click += OnAccentClick;
			break;
		case 10:
			CompactPhaseToggle = (ToggleSwitch)target;
			CompactPhaseToggle.Checked += OnSettingChanged;
			CompactPhaseToggle.Unchecked += OnSettingChanged;
			break;
		case 11:
			SplitActivityToggle = (ToggleSwitch)target;
			SplitActivityToggle.Checked += OnSettingChanged;
			SplitActivityToggle.Unchecked += OnSettingChanged;
			break;
		case 12:
			SpringSpeedLabel = (System.Windows.Controls.TextBlock)target;
			break;
		case 13:
			SpringSlider = (Slider)target;
			SpringSlider.ValueChanged += OnSettingChanged;
			break;
		case 14:
			FftToggle = (ToggleSwitch)target;
			FftToggle.Checked += OnSettingChanged;
			FftToggle.Unchecked += OnSettingChanged;
			break;
		case 15:
			BotMascotCombo = (ComboBox)target;
			BotMascotCombo.SelectionChanged += OnSettingChanged;
			break;
		case 16:
			NotchAutoHideToggle = (ToggleSwitch)target;
			NotchAutoHideToggle.Checked += OnSettingChanged;
			NotchAutoHideToggle.Unchecked += OnSettingChanged;
			break;
		case 17:
			LivingBotToggle = (ToggleSwitch)target;
			LivingBotToggle.Checked += OnSettingChanged;
			LivingBotToggle.Unchecked += OnSettingChanged;
			break;
		case 18:
			WellnessReminderToggle = (ToggleSwitch)target;
			WellnessReminderToggle.Checked += OnSettingChanged;
			WellnessReminderToggle.Unchecked += OnSettingChanged;
			break;
		case 19:
			DeviceAlertsToggle = (ToggleSwitch)target;
			DeviceAlertsToggle.Checked += OnSettingChanged;
			DeviceAlertsToggle.Unchecked += OnSettingChanged;
			break;
		case 20:
			BotOnlyToggle = (ToggleSwitch)target;
			BotOnlyToggle.Checked += OnSettingChanged;
			BotOnlyToggle.Unchecked += OnSettingChanged;
			break;
		case 21:
			FullscreenToggle = (ToggleSwitch)target;
			FullscreenToggle.Checked += OnSettingChanged;
			FullscreenToggle.Unchecked += OnSettingChanged;
			break;
		case 22:
			DockBehaviorCombo = (ComboBox)target;
			DockBehaviorCombo.SelectionChanged += OnSettingChanged;
			break;
		case 23:
			ReplaceTaskbarToggle = (ToggleSwitch)target;
			ReplaceTaskbarToggle.Checked += OnSettingChanged;
			ReplaceTaskbarToggle.Unchecked += OnSettingChanged;
			break;
		case 24:
			StartWithWindowsToggle = (ToggleSwitch)target;
			StartWithWindowsToggle.Checked += OnSettingChanged;
			StartWithWindowsToggle.Unchecked += OnSettingChanged;
			break;
		case 25:
			SfxToggle = (ToggleSwitch)target;
			SfxToggle.Checked += OnSettingChanged;
			SfxToggle.Unchecked += OnSettingChanged;
			break;
		case 26:
			LyricsToggle = (ToggleSwitch)target;
			LyricsToggle.Checked += OnSettingChanged;
			LyricsToggle.Unchecked += OnSettingChanged;
			break;
		case 27:
			((Wpf.Ui.Controls.Button)target).Click += OnOpenTdLoginClick;
			break;
		case 28:
			((Wpf.Ui.Controls.Button)target).Click += OnResetClick;
			break;
		case 29:
			((Wpf.Ui.Controls.Button)target).Click += OnCloseClick;
			break;
		case 30:
			((Wpf.Ui.Controls.Button)target).Click += OnSaveClick;
			break;
		default:
			_contentLoaded = true;
			break;
		}
	}
}
