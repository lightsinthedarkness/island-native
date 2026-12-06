using System;

namespace IslandNative.V2.Services;

public sealed class BotCompanionService
{
	public const double SleepThresholdSeconds = 300.0;

	public const double WellnessIntervalSeconds = 2700.0;

	private DateTime _lastTickUtc = DateTime.MinValue;

	private DateTime _celebrateUntilUtc = DateTime.MinValue;

	private DateTime _wakeWaveUntilUtc = DateTime.MinValue;

	private DateTime _snoozedUntilUtc = DateTime.MinValue;

	private double _activeSecondsSinceBreak;

	public bool IsSleeping { get; private set; }

	public double ActiveMinutesSinceBreak => _activeSecondsSinceBreak / 60.0;

	public event Action? WellnessReminderDue;

	public bool IsCelebrating(DateTime? nowUtc = null)
	{
		return (nowUtc ?? DateTime.UtcNow) < _celebrateUntilUtc;
	}

	public bool IsWakeWaving(DateTime? nowUtc = null)
	{
		return (nowUtc ?? DateTime.UtcNow) < _wakeWaveUntilUtc;
	}

	public void TriggerCelebration(double seconds = 2.6, DateTime? nowUtc = null)
	{
		DateTime dateTime = nowUtc ?? DateTime.UtcNow;
		IsSleeping = false;
		_celebrateUntilUtc = dateTime.AddSeconds(Math.Clamp(seconds, 0.5, 10.0));
	}

	public void AcknowledgeBreak(DateTime? nowUtc = null)
	{
		DateTime value = nowUtc ?? DateTime.UtcNow;
		_activeSecondsSinceBreak = 0.0;
		_snoozedUntilUtc = DateTime.MinValue;
		TriggerCelebration(2.6, value);
	}

	public void SnoozeBreak(int minutes = 15, DateTime? nowUtc = null)
	{
		_snoozedUntilUtc = (nowUtc ?? DateTime.UtcNow).AddMinutes(Math.Clamp(minutes, 1, 120));
	}

	public bool UpdateTick(double idleSeconds, DateTime nowUtc, bool livingBotEnabled, bool wellnessEnabled)
	{
		double num = ((_lastTickUtc == DateTime.MinValue) ? 0.0 : Math.Clamp((nowUtc - _lastTickUtc).TotalSeconds, 0.0, 5.0));
		_lastTickUtc = nowUtc;
		bool flag = livingBotEnabled && idleSeconds >= 300.0;
		if (IsSleeping && !flag)
		{
			_wakeWaveUntilUtc = nowUtc.AddSeconds(1.8);
		}
		IsSleeping = flag;
		if (!wellnessEnabled)
		{
			_activeSecondsSinceBreak = 0.0;
			return false;
		}
		if (idleSeconds >= 300.0)
		{
			_activeSecondsSinceBreak = 0.0;
			return false;
		}
		if (nowUtc < _snoozedUntilUtc)
		{
			return false;
		}
		_activeSecondsSinceBreak += num;
		if (_activeSecondsSinceBreak >= 2700.0)
		{
			_activeSecondsSinceBreak = 0.0;
			this.WellnessReminderDue?.Invoke();
			return true;
		}
		return false;
	}
}
