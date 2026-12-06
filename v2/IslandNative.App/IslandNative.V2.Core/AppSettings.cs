using System;
using System.CodeDom.Compiler;
using System.Collections.Generic;
using System.Diagnostics.CodeAnalysis;
using System.IO;
using System.Linq;
using System.Text.Json;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.ComponentModel.__Internals;

namespace IslandNative.V2.Core;

public class AppSettings : ObservableObject
{
	private static readonly JsonSerializerOptions JsonOpts = new JsonSerializerOptions
	{
		WriteIndented = true
	};

	[ObservableProperty]
	private VisualThemeStyle _visualStyle;

	[ObservableProperty]
	private NotchPlacementStyle _notchStyle;

	[ObservableProperty]
	private string _accentHex = "#60A5FA";

	[ObservableProperty]
	private bool _notchVisible = true;

	[ObservableProperty]
	private bool _notchAutoHide = true;

	[ObservableProperty]
	private bool _dockVisible = true;

	[ObservableProperty]
	private bool _botOnlyIdle;

	[ObservableProperty]
	private BotMascotStyle _botMascot;

	[ObservableProperty]
	private bool _audioFftEnabled = true;

	[ObservableProperty]
	private bool _iphoneNotifCompactPhase = true;

	[ObservableProperty]
	private bool _splitLiveActivityEnabled = true;

	[ObservableProperty]
	private bool _autoHideFullscreen = true;

	[ObservableProperty]
	private bool _dockWindowPreview = true;

	[ObservableProperty]
	private bool _replaceTaskbar;

	[ObservableProperty]
	private DockBehaviorMode _dockBehavior = DockBehaviorMode.AutoHide;

	[ObservableProperty]
	private bool _startWithWindows = true;

	[ObservableProperty]
	private bool _livingBotEnabled = true;

	[ObservableProperty]
	private bool _wellnessReminderEnabled = true;

	[ObservableProperty]
	private bool _deviceAlertsEnabled = true;

	[ObservableProperty]
	private bool _sfxEnabled = true;

	[ObservableProperty]
	private bool _lyricsEnabled = true;

	[ObservableProperty]
	private double _notifExpandSeconds = 4.2;

	[ObservableProperty]
	private double _notifCompactSeconds = 4.5;

	[ObservableProperty]
	private double _springSpeed = 1.0;

	[ObservableProperty]
	private double _notchOpacity = 0.96;

	[ObservableProperty]
	private List<string> _dockPins = new List<string>();

	public static string DataDir => Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "IslandNative");

	public static string SettingsPath => Path.Combine(DataDir, "v2-settings.json");

	public static string LegacyConfigPath => Path.Combine(DataDir, "config.txt");

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public VisualThemeStyle VisualStyle
	{
		get
		{
			return _visualStyle;
		}
		set
		{
			if (!EqualityComparer<VisualThemeStyle>.Default.Equals(_visualStyle, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.VisualStyle);
				_visualStyle = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.VisualStyle);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public NotchPlacementStyle NotchStyle
	{
		get
		{
			return _notchStyle;
		}
		set
		{
			if (!EqualityComparer<NotchPlacementStyle>.Default.Equals(_notchStyle, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.NotchStyle);
				_notchStyle = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.NotchStyle);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public string AccentHex
	{
		get
		{
			return _accentHex;
		}
		[MemberNotNull("_accentHex")]
		set
		{
			if (!EqualityComparer<string>.Default.Equals(_accentHex, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.AccentHex);
				_accentHex = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.AccentHex);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public bool NotchVisible
	{
		get
		{
			return _notchVisible;
		}
		set
		{
			if (!EqualityComparer<bool>.Default.Equals(_notchVisible, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.NotchVisible);
				_notchVisible = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.NotchVisible);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public bool NotchAutoHide
	{
		get
		{
			return _notchAutoHide;
		}
		set
		{
			if (!EqualityComparer<bool>.Default.Equals(_notchAutoHide, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.NotchAutoHide);
				_notchAutoHide = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.NotchAutoHide);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public bool DockVisible
	{
		get
		{
			return _dockVisible;
		}
		set
		{
			if (!EqualityComparer<bool>.Default.Equals(_dockVisible, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.DockVisible);
				_dockVisible = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.DockVisible);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public bool BotOnlyIdle
	{
		get
		{
			return _botOnlyIdle;
		}
		set
		{
			if (!EqualityComparer<bool>.Default.Equals(_botOnlyIdle, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.BotOnlyIdle);
				_botOnlyIdle = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.BotOnlyIdle);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public BotMascotStyle BotMascot
	{
		get
		{
			return _botMascot;
		}
		set
		{
			if (!EqualityComparer<BotMascotStyle>.Default.Equals(_botMascot, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.BotMascot);
				_botMascot = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.BotMascot);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public bool AudioFftEnabled
	{
		get
		{
			return _audioFftEnabled;
		}
		set
		{
			if (!EqualityComparer<bool>.Default.Equals(_audioFftEnabled, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.AudioFftEnabled);
				_audioFftEnabled = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.AudioFftEnabled);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public bool IphoneNotifCompactPhase
	{
		get
		{
			return _iphoneNotifCompactPhase;
		}
		set
		{
			if (!EqualityComparer<bool>.Default.Equals(_iphoneNotifCompactPhase, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.IphoneNotifCompactPhase);
				_iphoneNotifCompactPhase = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.IphoneNotifCompactPhase);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public bool SplitLiveActivityEnabled
	{
		get
		{
			return _splitLiveActivityEnabled;
		}
		set
		{
			if (!EqualityComparer<bool>.Default.Equals(_splitLiveActivityEnabled, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.SplitLiveActivityEnabled);
				_splitLiveActivityEnabled = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.SplitLiveActivityEnabled);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public bool AutoHideFullscreen
	{
		get
		{
			return _autoHideFullscreen;
		}
		set
		{
			if (!EqualityComparer<bool>.Default.Equals(_autoHideFullscreen, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.AutoHideFullscreen);
				_autoHideFullscreen = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.AutoHideFullscreen);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public bool DockWindowPreview
	{
		get
		{
			return _dockWindowPreview;
		}
		set
		{
			if (!EqualityComparer<bool>.Default.Equals(_dockWindowPreview, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.DockWindowPreview);
				_dockWindowPreview = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.DockWindowPreview);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public bool ReplaceTaskbar
	{
		get
		{
			return _replaceTaskbar;
		}
		set
		{
			if (!EqualityComparer<bool>.Default.Equals(_replaceTaskbar, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.ReplaceTaskbar);
				_replaceTaskbar = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.ReplaceTaskbar);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public DockBehaviorMode DockBehavior
	{
		get
		{
			return _dockBehavior;
		}
		set
		{
			if (!EqualityComparer<DockBehaviorMode>.Default.Equals(_dockBehavior, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.DockBehavior);
				_dockBehavior = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.DockBehavior);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public bool StartWithWindows
	{
		get
		{
			return _startWithWindows;
		}
		set
		{
			if (!EqualityComparer<bool>.Default.Equals(_startWithWindows, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.StartWithWindows);
				_startWithWindows = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.StartWithWindows);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public bool LivingBotEnabled
	{
		get
		{
			return _livingBotEnabled;
		}
		set
		{
			if (!EqualityComparer<bool>.Default.Equals(_livingBotEnabled, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.LivingBotEnabled);
				_livingBotEnabled = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.LivingBotEnabled);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public bool WellnessReminderEnabled
	{
		get
		{
			return _wellnessReminderEnabled;
		}
		set
		{
			if (!EqualityComparer<bool>.Default.Equals(_wellnessReminderEnabled, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.WellnessReminderEnabled);
				_wellnessReminderEnabled = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.WellnessReminderEnabled);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public bool DeviceAlertsEnabled
	{
		get
		{
			return _deviceAlertsEnabled;
		}
		set
		{
			if (!EqualityComparer<bool>.Default.Equals(_deviceAlertsEnabled, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.DeviceAlertsEnabled);
				_deviceAlertsEnabled = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.DeviceAlertsEnabled);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public bool SfxEnabled
	{
		get
		{
			return _sfxEnabled;
		}
		set
		{
			if (!EqualityComparer<bool>.Default.Equals(_sfxEnabled, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.SfxEnabled);
				_sfxEnabled = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.SfxEnabled);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public bool LyricsEnabled
	{
		get
		{
			return _lyricsEnabled;
		}
		set
		{
			if (!EqualityComparer<bool>.Default.Equals(_lyricsEnabled, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.LyricsEnabled);
				_lyricsEnabled = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.LyricsEnabled);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public double NotifExpandSeconds
	{
		get
		{
			return _notifExpandSeconds;
		}
		set
		{
			if (!EqualityComparer<double>.Default.Equals(_notifExpandSeconds, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.NotifExpandSeconds);
				_notifExpandSeconds = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.NotifExpandSeconds);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public double NotifCompactSeconds
	{
		get
		{
			return _notifCompactSeconds;
		}
		set
		{
			if (!EqualityComparer<double>.Default.Equals(_notifCompactSeconds, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.NotifCompactSeconds);
				_notifCompactSeconds = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.NotifCompactSeconds);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public double SpringSpeed
	{
		get
		{
			return _springSpeed;
		}
		set
		{
			if (!EqualityComparer<double>.Default.Equals(_springSpeed, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.SpringSpeed);
				_springSpeed = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.SpringSpeed);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public double NotchOpacity
	{
		get
		{
			return _notchOpacity;
		}
		set
		{
			if (!EqualityComparer<double>.Default.Equals(_notchOpacity, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.NotchOpacity);
				_notchOpacity = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.NotchOpacity);
			}
		}
	}

	[GeneratedCode("CommunityToolkit.Mvvm.SourceGenerators.ObservablePropertyGenerator", "8.4.0.0")]
	[ExcludeFromCodeCoverage]
	public List<string> DockPins
	{
		get
		{
			return _dockPins;
		}
		[MemberNotNull("_dockPins")]
		set
		{
			if (!EqualityComparer<List<string>>.Default.Equals(_dockPins, value))
			{
				OnPropertyChanging(__KnownINotifyPropertyChangingArgs.DockPins);
				_dockPins = value;
				OnPropertyChanged(__KnownINotifyPropertyChangedArgs.DockPins);
			}
		}
	}

	public ThemePalette GetPalette()
	{
		return VisualStyle switch
		{
			VisualThemeStyle.ObsidianGlass => new ThemePalette("#0B0E14", "#141A26", "#111622", "#28FFFFFF", "#F8FAFC", "#94A3B8", AccentHex, "#34D399", "#F59E0B", 18f, 24f, 18f), 
			VisualThemeStyle.PrecisionTelemetry => new ThemePalette("#080D0F", "#0D181C", "#0A1316", "#FF245059", "#D8F5EE", "#6FA8A0", "#5FD07A", "#5FD07A", "#F59E0B", 8f, 12f, 10f), 
			_ => new ThemePalette("#212633", "#2A3040", "#181C26", "#26FFFFFF", "#F8FAFC", "#9CA3AF", AccentHex, "#34D399", "#F59E0B", 16f, 22f, 14f), 
		};
	}

	public static AppSettings Load(string? customPath = null, string? legacyConfigPath = null)
	{
		string path = customPath ?? SettingsPath;
		if (File.Exists(path))
		{
			try
			{
				AppSettings appSettings = JsonSerializer.Deserialize<AppSettings>(File.ReadAllText(path), JsonOpts);
				if (appSettings != null)
				{
					appSettings.Normalize();
					return appSettings;
				}
			}
			catch
			{
			}
		}
		AppSettings appSettings2 = new AppSettings();
		appSettings2.ImportLegacyPins(legacyConfigPath ?? LegacyConfigPath);
		appSettings2.Normalize();
		return appSettings2;
	}

	public void Save(string? customPath = null)
	{
		Normalize();
		string text = customPath ?? SettingsPath;
		string directoryName = Path.GetDirectoryName(text);
		if (!string.IsNullOrEmpty(directoryName))
		{
			Directory.CreateDirectory(directoryName);
		}
		string text2 = text + ".tmp";
		string contents = JsonSerializer.Serialize(this, JsonOpts);
		File.WriteAllText(text2, contents);
		File.Move(text2, text, overwrite: true);
	}

	public void Normalize()
	{
		if (string.IsNullOrWhiteSpace(AccentHex) || !AccentHex.StartsWith('#'))
		{
			AccentHex = "#60A5FA";
		}
		NotifExpandSeconds = Math.Clamp(NotifExpandSeconds, 2.0, 15.0);
		NotifCompactSeconds = Math.Clamp(NotifCompactSeconds, 1.5, 15.0);
		SpringSpeed = Math.Clamp(SpringSpeed, 0.5, 2.0);
		NotchOpacity = Math.Clamp(NotchOpacity, 0.65, 1.0);
		if (DockPins == null)
		{
			List<string> list = (DockPins = new List<string>());
		}
	}

	private void ImportLegacyPins(string legacyPath)
	{
		if (!File.Exists(legacyPath))
		{
			return;
		}
		try
		{
			string[] array = File.ReadAllLines(legacyPath);
			for (int i = 0; i < array.Length; i++)
			{
				string text = array[i].Trim();
				if (text.StartsWith("dock.pins=", StringComparison.OrdinalIgnoreCase))
				{
					string text2 = text;
					int length = "dock.pins=".Length;
					string text3 = text2.Substring(length, text2.Length - length);
					DockPins = text3.Split(';', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries).Distinct<string>(StringComparer.OrdinalIgnoreCase).Take(14)
						.ToList();
				}
				else if (text.StartsWith("notch.style=", StringComparison.OrdinalIgnoreCase))
				{
					string text2 = text;
					int length = "notch.style=".Length;
					string text4 = text2.Substring(length, text2.Length - length).Trim();
					NotchStyle = (text4.Equals("attached", StringComparison.OrdinalIgnoreCase) ? NotchPlacementStyle.Attached : NotchPlacementStyle.Floating);
				}
				else if (text.StartsWith("taskbar=", StringComparison.OrdinalIgnoreCase))
				{
					string text2 = text;
					int length = "taskbar=".Length;
					string text5 = text2.Substring(length, text2.Length - length).Trim();
					ReplaceTaskbar = text5 == "1" || text5.Equals("true", StringComparison.OrdinalIgnoreCase);
				}
				else if (text.StartsWith("dock.behavior=", StringComparison.OrdinalIgnoreCase))
				{
					string text2 = text;
					int length = "dock.behavior=".Length;
					string text6 = text2.Substring(length, text2.Length - length).Trim().ToLowerInvariant();
					DockBehaviorMode dockBehavior = ((!(text6 == "fixed")) ? ((!(text6 == "peek")) ? DockBehaviorMode.AutoHide : DockBehaviorMode.Peek) : DockBehaviorMode.Fixed);
					DockBehavior = dockBehavior;
				}
			}
		}
		catch
		{
		}
	}
}
