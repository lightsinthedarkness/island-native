using System;
using IslandNative.V2.Services;

namespace IslandNative.V2.Core;

public sealed class DynamicIslandStateMachine
{
	private DateTime _notifEnteredAt;

	private DateTime _notifCompactAt;

	private DateTime _hudEnteredAt;

	private DateTime _deviceAlertEnteredAt;

	private DateTime _lastInteractionAt = DateTime.MinValue;

	private bool _isTucked;

	private bool _isHovered;

	private bool _hasActiveMedia;

	private bool _hasActiveTimer;

	private bool _hasActiveAgent;

	private bool _hasPendingApproval;

	private bool _commandBarOpen;

	private int _manualPanelMode;

	public IslandSurface CurrentSurface { get; private set; }

	public NotificationItem? ActiveNotification { get; private set; }

	public HudEvent? ActiveHud { get; private set; }

	public DeviceAlertEvent? ActiveDeviceAlert { get; private set; }

	public NotchSpring LastSpring { get; private set; }

	public double NotificationProgress { get; private set; }

	public bool HasSplitActivity(AppSettings settings)
	{
		if (settings.SplitLiveActivityEnabled && !_isTucked && !_hasPendingApproval && !_commandBarOpen && ActiveDeviceAlert == null && ActiveHud == null && _manualPanelMode == 0)
		{
			if ((CurrentSurface != IslandSurface.NotifCompact || !_hasActiveMedia) && (CurrentSurface != IslandSurface.MediaPill || (!_hasActiveTimer && !_hasActiveAgent)))
			{
				if (CurrentSurface == IslandSurface.AgentPill)
				{
					return _hasActiveMedia;
				}
				return false;
			}
			return true;
		}
		return false;
	}

	public void SetMediaActive(bool active)
	{
		_hasActiveMedia = active;
		RecomputeBaseSurface();
	}

	public void SetTimerActive(bool active)
	{
		_hasActiveTimer = active;
		RecomputeBaseSurface();
	}

	public void SetAgentActive(bool active)
	{
		_hasActiveAgent = active;
		RecomputeBaseSurface();
	}

	public void SetApprovalPending(bool pending)
	{
		_hasPendingApproval = pending;
		if (pending)
		{
			_isTucked = false;
			CurrentSurface = IslandSurface.AgentApproval;
			LastSpring = NotchSpring.Alert;
		}
		else
		{
			RecomputeBaseSurface(NotchSpring.Dismiss);
		}
	}

	public void SetHovered(bool hovered, DateTime now)
	{
		_isHovered = hovered;
		if (!_isTucked)
		{
			_lastInteractionAt = now;
		}
		if (hovered && CurrentSurface == IslandSurface.NotifCompact)
		{
			ExpandNotification(now);
		}
		else
		{
			RecomputeBaseSurface();
		}
	}

	public void Untuck(DateTime now)
	{
		if (!_hasPendingApproval)
		{
			_isTucked = false;
			_lastInteractionAt = now;
			RecomputeBaseSurface(NotchSpring.Appear);
		}
	}

	public void Tuck()
	{
		if (!_hasPendingApproval)
		{
			_manualPanelMode = 0;
			_commandBarOpen = false;
			ActiveNotification = null;
			ActiveDeviceAlert = null;
			ActiveHud = null;
			_isTucked = true;
			CurrentSurface = IslandSurface.Tucked;
			LastSpring = NotchSpring.Dismiss;
		}
	}

	public void ToggleTuck()
	{
		if (!_hasPendingApproval)
		{
			if (_isTucked)
			{
				Untuck(DateTime.UtcNow);
			}
			else
			{
				Tuck();
			}
		}
	}

	public void CyclePanelMode(int delta)
	{
		if (!_hasPendingApproval)
		{
			if (_isTucked)
			{
				_isTucked = false;
			}
			_lastInteractionAt = DateTime.UtcNow;
			ActiveNotification = null;
			_manualPanelMode = (_manualPanelMode + delta + 7) % 7;
			RecomputeBaseSurface((delta > 0) ? NotchSpring.Expand : NotchSpring.Collapse);
		}
	}

	public void OpenPanel(int mode)
	{
		if (!_hasPendingApproval)
		{
			_isTucked = false;
			_commandBarOpen = false;
			_lastInteractionAt = DateTime.UtcNow;
			ActiveDeviceAlert = null;
			ActiveHud = null;
			ActiveNotification = null;
			_manualPanelMode = Math.Clamp(mode, 0, 6);
			RecomputeBaseSurface((mode != 0) ? NotchSpring.Expand : NotchSpring.Collapse);
		}
	}

	public void OpenCommandBar()
	{
		if (!_hasPendingApproval)
		{
			_isTucked = false;
			_manualPanelMode = 0;
			_lastInteractionAt = DateTime.UtcNow;
			ActiveDeviceAlert = null;
			ActiveHud = null;
			ActiveNotification = null;
			_commandBarOpen = true;
			CurrentSurface = IslandSurface.CommandBar;
			LastSpring = NotchSpring.Expand;
		}
	}

	public void CloseCommandBar()
	{
		if (_commandBarOpen)
		{
			_commandBarOpen = false;
			_lastInteractionAt = DateTime.UtcNow;
			RecomputeBaseSurface(NotchSpring.Collapse);
		}
	}

	public void PushDeviceAlert(DeviceAlertEvent alert, DateTime now)
	{
		if (!_hasPendingApproval && !_commandBarOpen && (!(ActiveNotification != null) || CurrentSurface != IslandSurface.NotifExpanded))
		{
			_isTucked = false;
			ActiveHud = null;
			ActiveDeviceAlert = alert;
			_deviceAlertEnteredAt = now;
			CurrentSurface = IslandSurface.DeviceAlert;
			LastSpring = NotchSpring.Alert;
		}
	}

	public void DismissDeviceAlert(DateTime? now = null)
	{
		if (!(ActiveDeviceAlert == null))
		{
			ActiveDeviceAlert = null;
			_lastInteractionAt = now ?? DateTime.UtcNow;
			RecomputeBaseSurface(NotchSpring.Collapse);
		}
	}

	public void PushHud(HudEvent hud, DateTime now)
	{
		if (!_hasPendingApproval && !_commandBarOpen && _manualPanelMode <= 0 && !(ActiveDeviceAlert != null) && (!(ActiveNotification != null) || CurrentSurface != IslandSurface.NotifExpanded))
		{
			ActiveHud = hud;
			_hudEnteredAt = now;
			CurrentSurface = IslandSurface.SystemHud;
			LastSpring = NotchSpring.Expand;
		}
	}

	public void PushNotification(NotificationItem item, DateTime now)
	{
		if (!_hasPendingApproval)
		{
			_isTucked = false;
			_commandBarOpen = false;
			ActiveDeviceAlert = null;
			ActiveHud = null;
			_manualPanelMode = 0;
			ActiveNotification = item;
			_notifEnteredAt = now;
			_notifCompactAt = now;
			NotificationProgress = 1.0;
			CurrentSurface = IslandSurface.NotifExpanded;
			LastSpring = NotchSpring.Alert;
		}
	}

	public void ExpandNotification(DateTime now)
	{
		if (!(ActiveNotification == null) && !_hasPendingApproval)
		{
			_notifEnteredAt = now;
			NotificationProgress = 1.0;
			CurrentSurface = IslandSurface.NotifExpanded;
			LastSpring = NotchSpring.Expand;
		}
	}

	public void DismissNotification()
	{
		ActiveNotification = null;
		NotificationProgress = 0.0;
		RecomputeBaseSurface(NotchSpring.Dismiss);
	}

	public void Tick(DateTime now, AppSettings settings, bool isTypingReply = false)
	{
		if (_hasPendingApproval)
		{
			return;
		}
		if (ActiveDeviceAlert != null && CurrentSurface == IslandSurface.DeviceAlert)
		{
			if (_isHovered)
			{
				_deviceAlertEnteredAt = now;
			}
			else if ((now - _deviceAlertEnteredAt).TotalSeconds >= ActiveDeviceAlert.DurationSeconds)
			{
				ActiveDeviceAlert = null;
				_lastInteractionAt = now;
				RecomputeBaseSurface(NotchSpring.Collapse);
			}
		}
		else if (ActiveHud != null && CurrentSurface == IslandSurface.SystemHud)
		{
			if ((now - _hudEnteredAt).TotalSeconds >= 1.8)
			{
				ActiveHud = null;
				_lastInteractionAt = now;
				RecomputeBaseSurface(NotchSpring.Collapse);
			}
		}
		else if (ActiveNotification != null)
		{
			if (_isHovered || isTypingReply)
			{
				if (CurrentSurface == IslandSurface.NotifExpanded)
				{
					_notifEnteredAt = now;
				}
				else if (CurrentSurface == IslandSurface.NotifCompact)
				{
					_notifCompactAt = now;
				}
			}
			else if (CurrentSurface == IslandSurface.NotifExpanded)
			{
				double totalSeconds = (now - _notifEnteredAt).TotalSeconds;
				NotificationProgress = Math.Clamp(1.0 - totalSeconds / settings.NotifExpandSeconds, 0.0, 1.0);
				if (totalSeconds >= settings.NotifExpandSeconds)
				{
					if (settings.IphoneNotifCompactPhase)
					{
						CurrentSurface = IslandSurface.NotifCompact;
						_notifCompactAt = now;
						NotificationProgress = 1.0;
						LastSpring = NotchSpring.Collapse;
					}
					else
					{
						_lastInteractionAt = now;
						DismissNotification();
					}
				}
			}
			else if (CurrentSurface == IslandSurface.NotifCompact)
			{
				double totalSeconds2 = (now - _notifCompactAt).TotalSeconds;
				NotificationProgress = Math.Clamp(1.0 - totalSeconds2 / settings.NotifCompactSeconds, 0.0, 1.0);
				if (totalSeconds2 >= settings.NotifCompactSeconds)
				{
					_lastInteractionAt = now;
					DismissNotification();
				}
			}
		}
		else if (_commandBarOpen || _isHovered || isTypingReply)
		{
			if (!_isTucked)
			{
				_lastInteractionAt = now;
			}
		}
		else if (settings.NotchAutoHide && !_isTucked)
		{
			double num = ((_manualPanelMode > 0) ? 8.0 : 3.8);
			if (_lastInteractionAt == DateTime.MinValue)
			{
				_lastInteractionAt = now;
			}
			else if ((now - _lastInteractionAt).TotalSeconds >= num)
			{
				_manualPanelMode = 0;
				_isTucked = true;
				CurrentSurface = IslandSurface.Tucked;
				LastSpring = NotchSpring.Dismiss;
			}
		}
	}

	public IslandShape ComputeShape(AppSettings settings)
	{
		ThemePalette palette = settings.GetPalette();
		bool showSplitPill = HasSplitActivity(settings);
		switch (CurrentSurface)
		{
		case IslandSurface.Tucked:
			return new IslandShape(76f, 3f, 1.5f, ShowSplitPill: false);
		case IslandSurface.SystemHud:
			return new IslandShape(276f, 42f, 21f, ShowSplitPill: false);
		case IslandSurface.DeviceAlert:
		{
			DeviceAlertEvent? activeDeviceAlert = ActiveDeviceAlert;
			return ((object)activeDeviceAlert != null && activeDeviceAlert.Kind == DeviceAlertKind.WellnessReminder) ? new IslandShape(412f, 84f, MathF.Max(palette.CardRadius, 22f), ShowSplitPill: false) : new IslandShape(320f, 48f, 24f, ShowSplitPill: false);
		}
		case IslandSurface.CommandBar:
			return new IslandShape(480f, 242f, MathF.Max(palette.CardRadius, 22f), ShowSplitPill: false);
		case IslandSurface.AgentApproval:
			return new IslandShape(468f, 188f, MathF.Max(palette.CardRadius, 22f), ShowSplitPill: false);
		case IslandSurface.NotifExpanded:
		{
			NotificationItem? activeNotification = ActiveNotification;
			return ((object)activeNotification != null && activeNotification.IsChat) ? new IslandShape(476f, 158f, MathF.Max(palette.CardRadius, 24f), ShowSplitPill: false) : new IslandShape(448f, 108f, MathF.Max(palette.CardRadius, 24f), ShowSplitPill: false);
		}
		case IslandSurface.NotifCompact:
			return new IslandShape(312f, 42f, 21f, showSplitPill);
		case IslandSurface.MediaPanel:
			return new IslandShape(440f, 208f, palette.CardRadius, ShowSplitPill: false);
		case IslandSurface.HardwarePanel:
			return new IslandShape(468f, 252f, palette.CardRadius, ShowSplitPill: false);
		case IslandSurface.FocusTimerPanel:
			return new IslandShape(440f, 198f, palette.CardRadius, ShowSplitPill: false);
		case IslandSurface.ShelfPanel:
			return new IslandShape(460f, 224f, palette.CardRadius, ShowSplitPill: false);
		case IslandSurface.CalendarPanel:
			return new IslandShape(468f, 274f, palette.CardRadius, ShowSplitPill: false);
		case IslandSurface.TrayPanel:
			return new IslandShape(468f, 232f, palette.CardRadius, ShowSplitPill: false);
		case IslandSurface.AgentPill:
			return new IslandShape(308f, 40f, 20f, showSplitPill);
		case IslandSurface.MediaPill:
			return new IslandShape(384f, 40f, 20f, showSplitPill);
		case IslandSurface.HoverPeek:
			return settings.BotOnlyIdle ? new IslandShape(126f, 38f, 19f, ShowSplitPill: false) : new IslandShape(270f, 40f, 20f, ShowSplitPill: false);
		default:
			return settings.BotOnlyIdle ? new IslandShape(72f, 34f, 17f, ShowSplitPill: false) : new IslandShape(246f, 36f, palette.PillRadius, ShowSplitPill: false);
		}
	}

	private void RecomputeBaseSurface(NotchSpring? spring = null)
	{
		if (_hasPendingApproval)
		{
			CurrentSurface = IslandSurface.AgentApproval;
		}
		else if (_commandBarOpen)
		{
			CurrentSurface = IslandSurface.CommandBar;
		}
		else if (ActiveDeviceAlert != null)
		{
			CurrentSurface = IslandSurface.DeviceAlert;
		}
		else if (ActiveHud != null)
		{
			CurrentSurface = IslandSurface.SystemHud;
		}
		else if (_isTucked)
		{
			CurrentSurface = IslandSurface.Tucked;
		}
		else if (!(ActiveNotification != null))
		{
			if (_manualPanelMode > 0)
			{
				CurrentSurface = _manualPanelMode switch
				{
					1 => IslandSurface.MediaPanel, 
					2 => IslandSurface.HardwarePanel, 
					3 => IslandSurface.FocusTimerPanel, 
					4 => IslandSurface.ShelfPanel, 
					5 => IslandSurface.CalendarPanel, 
					_ => IslandSurface.TrayPanel, 
				};
				LastSpring = spring ?? NotchSpring.Expand;
			}
			else if (_hasActiveAgent)
			{
				CurrentSurface = IslandSurface.AgentPill;
				LastSpring = spring.GetValueOrDefault();
			}
			else if (_hasActiveMedia)
			{
				CurrentSurface = IslandSurface.MediaPill;
				LastSpring = spring.GetValueOrDefault();
			}
			else
			{
				CurrentSurface = (_isHovered ? IslandSurface.HoverPeek : IslandSurface.Idle);
				LastSpring = (NotchSpring)(((int?)spring) ?? (_isHovered ? 1 : 2));
			}
		}
	}
}
