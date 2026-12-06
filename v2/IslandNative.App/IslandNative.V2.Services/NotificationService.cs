using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading;
using System.Xml.Linq;
using IslandNative.V2.Core;
using Microsoft.Data.Sqlite;

namespace IslandNative.V2.Services;

public sealed class NotificationService : IDisposable
{
	private readonly Timer _pollTimer;

	private readonly object _histGate = new object();

	private readonly List<NotificationItem> _history = new List<NotificationItem>();

	private long _lastArrival;

	private long _lastId;

	private bool _initialized;

	private bool _busy;

	public IReadOnlyList<NotificationItem> History
	{
		get
		{
			lock (_histGate)
			{
				return _history.ToList();
			}
		}
	}

	private static string DbPath => Path.Combine(
		Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
		"Microsoft", "Windows", "Notifications", "wpndatabase.db");

	public event Action<NotificationItem>? NotificationArrived;

	public event Action? HistoryChanged;

	public void RecordHistory(NotificationItem item)
	{
		if (item == null)
		{
			return;
		}
		lock (_histGate)
		{
			_history.RemoveAll((NotificationItem x) => x.Id == item.Id || (x.AppName.Equals(item.AppName, StringComparison.OrdinalIgnoreCase) && x.Sender.Equals(item.Sender, StringComparison.OrdinalIgnoreCase) && x.Message.Equals(item.Message, StringComparison.OrdinalIgnoreCase)));
			_history.Insert(0, item);
			if (_history.Count > 25)
			{
				_history.RemoveRange(25, _history.Count - 25);
			}
		}
		this.HistoryChanged?.Invoke();
	}

	public void ClearHistory()
	{
		lock (_histGate)
		{
			_history.Clear();
		}
		this.HistoryChanged?.Invoke();
	}

	public NotificationService()
	{
		_pollTimer = new Timer(delegate
		{
			PollOnce();
		}, null, TimeSpan.FromSeconds(1.5), TimeSpan.FromSeconds(2.5));
	}

	public void TriggerSampleNotification(bool isChat = true)
	{
		NotificationItem notificationItem = (isChat ? new NotificationItem(Guid.NewGuid().ToString("N"), "Telegram", "Rina", "mabar ntar malam? lagi nungguin di lobby nih", DateTime.Now, IsChat: true, "#38BDF8", 0L) : new NotificationItem(Guid.NewGuid().ToString("N"), "Calendar", "Meeting Desain v2", "Dimulai dalam 10 menit · Google Meet", DateTime.Now, IsChat: false, "#60A5FA", 0L));
		RecordHistory(notificationItem);
		this.NotificationArrived?.Invoke(notificationItem);
	}

	private void PollOnce()
	{
		if (_busy || !File.Exists(DbPath))
		{
			return;
		}
		_busy = true;
		try
		{
			using SqliteConnection sqliteConnection = new SqliteConnection(new SqliteConnectionStringBuilder
			{
				DataSource = DbPath,
				Mode = SqliteOpenMode.ReadOnly,
				Cache = SqliteCacheMode.Shared
			}.ToString());
			sqliteConnection.Open();
			if (!_initialized)
			{
				using (SqliteCommand sqliteCommand = sqliteConnection.CreateCommand())
				{
					sqliteCommand.CommandText = "SELECT IFNULL(MAX(ArrivalTime),0), IFNULL(MAX(Id),0) FROM Notification WHERE Type='toast'";
					using SqliteDataReader sqliteDataReader = sqliteCommand.ExecuteReader();
					if (sqliteDataReader.Read())
					{
						_lastArrival = sqliteDataReader.GetInt64(0);
						_lastId = sqliteDataReader.GetInt64(1);
					}
					sqliteDataReader.Close();
					using SqliteCommand sqliteCommand2 = sqliteConnection.CreateCommand();
					sqliteCommand2.CommandText = "\n                    SELECT n.Id, n.ArrivalTime, h.PrimaryId, CAST(n.Payload AS TEXT)\n                    FROM Notification n\n                    LEFT JOIN NotificationHandler h ON h.RecordId = n.HandlerId\n                    WHERE n.Type = 'toast'\n                    ORDER BY n.ArrivalTime DESC, n.Id DESC\n                    LIMIT 15";
					using SqliteDataReader sqliteDataReader2 = sqliteCommand2.ExecuteReader();
					List<NotificationItem> list = new List<NotificationItem>();
					while (sqliteDataReader2.Read())
					{
						long @int = sqliteDataReader2.GetInt64(0);
						long fileTime = (sqliteDataReader2.IsDBNull(1) ? 0 : sqliteDataReader2.GetInt64(1));
						string primaryAppId = (sqliteDataReader2.IsDBNull(2) ? "" : sqliteDataReader2.GetString(2));
						string xmlPayload = (sqliteDataReader2.IsDBNull(3) ? "" : sqliteDataReader2.GetString(3));
						DateTime value = TryFromFileTime(fileTime);
						NotificationItem notificationItem = ParseToast(@int.ToString(), primaryAppId, xmlPayload, value);
						if (notificationItem != null)
						{
							list.Add(notificationItem);
						}
					}
					for (int num = list.Count - 1; num >= 0; num--)
					{
						RecordHistory(list[num]);
					}
					_initialized = true;
					return;
				}
			}
			using SqliteCommand sqliteCommand3 = sqliteConnection.CreateCommand();
			sqliteCommand3.CommandText = "\n                SELECT n.Id, n.ArrivalTime, h.PrimaryId, CAST(n.Payload AS TEXT)\n                FROM Notification n\n                LEFT JOIN NotificationHandler h ON h.RecordId = n.HandlerId\n                WHERE n.Type = 'toast'\n                  AND (n.ArrivalTime > $arr OR (n.ArrivalTime = $arr AND n.Id > $id))\n                ORDER BY n.ArrivalTime ASC, n.Id ASC\n                LIMIT 6";
			sqliteCommand3.Parameters.AddWithValue("$arr", _lastArrival);
			sqliteCommand3.Parameters.AddWithValue("$id", _lastId);
			using SqliteDataReader sqliteDataReader3 = sqliteCommand3.ExecuteReader();
			while (sqliteDataReader3.Read())
			{
				long int2 = sqliteDataReader3.GetInt64(0);
				long int3 = sqliteDataReader3.GetInt64(1);
				string primaryAppId2 = (sqliteDataReader3.IsDBNull(2) ? "" : sqliteDataReader3.GetString(2));
				string xmlPayload2 = (sqliteDataReader3.IsDBNull(3) ? "" : sqliteDataReader3.GetString(3));
				_lastArrival = int3;
				_lastId = int2;
				NotificationItem notificationItem2 = ParseToast(int2.ToString(), primaryAppId2, xmlPayload2, TryFromFileTime(int3));
				if (notificationItem2 != null)
				{
					RecordHistory(notificationItem2);
					this.NotificationArrived?.Invoke(notificationItem2);
				}
			}
		}
		catch
		{
		}
		finally
		{
			_busy = false;
		}
	}

	private static DateTime TryFromFileTime(long fileTime)
	{
		try
		{
			if (fileTime > 100000000000000000L)
			{
				return DateTime.FromFileTime(fileTime);
			}
		}
		catch
		{
		}
		return DateTime.Now;
	}

	public static NotificationItem? ParseToast(string id, string primaryAppId, string xmlPayload, DateTime? timestamp = null)
	{
		if (string.IsNullOrWhiteSpace(xmlPayload))
		{
			return null;
		}
		try
		{
			List<string> list = (from t in XDocument.Parse(xmlPayload).Descendants("text")
				select (t.Value ?? "").Trim() into s
				where !string.IsNullOrEmpty(s)
				select s).ToList();
			if (list.Count == 0)
			{
				return null;
			}
			string text = FriendlyAppName(primaryAppId);
			string sender = list[0];
			string message = ((list.Count > 1) ? string.Join(" · ", list.Skip(1)) : text);
			bool isChat = IsChatApp(primaryAppId, text);
			string accentHex = AccentForApp(text);
			return new NotificationItem(id, text, sender, message, timestamp ?? DateTime.Now, isChat, accentHex, 0L);
		}
		catch
		{
			return null;
		}
	}

	public static string FriendlyAppName(string primaryId)
	{
		string text = (primaryId ?? "").ToLowerInvariant();
		if (text.Contains("telegram"))
		{
			return "Telegram";
		}
		if (text.Contains("whatsapp"))
		{
			return "WhatsApp";
		}
		if (text.Contains("discord"))
		{
			return "Discord";
		}
		if (text.Contains("slack"))
		{
			return "Slack";
		}
		if (text.Contains("teams"))
		{
			return "Teams";
		}
		if (text.Contains("outlook") || text.Contains("mail"))
		{
			return "Mail";
		}
		if (text.Contains("brave"))
		{
			return "Brave";
		}
		if (text.Contains("chrome"))
		{
			return "Chrome";
		}
		if (text.Contains("spotify"))
		{
			return "Spotify";
		}
		if (text.Contains("screensketch"))
		{
			return "Snipping Tool";
		}
		if (text.Contains("immersivecontrolpanel"))
		{
			return "Windows Settings";
		}
		if (text.Contains("securitycenter"))
		{
			return "Windows Security";
		}
		if (text.Contains("egui"))
		{
			return "ESET Security";
		}
		if (string.IsNullOrWhiteSpace(primaryId))
		{
			return "Windows";
		}
		int num = primaryId.IndexOf('!');
		string text2 = ((num > 0) ? primaryId.Substring(0, num) : primaryId);
		int num2 = text2.IndexOf('_');
		if (num2 > 0)
		{
			text2 = text2.Substring(0, num2);
		}
		int num3 = text2.LastIndexOf('.');
		string text3;
		if (num3 < 0 || num3 + 1 >= text2.Length)
		{
			text3 = text2;
		}
		else
		{
			string text4 = text2;
			int num4 = num3 + 1;
			text3 = text4.Substring(num4, text4.Length - num4);
		}
		string text5 = text3;
		if (!string.IsNullOrWhiteSpace(text5))
		{
			return text5;
		}
		return "Windows";
	}

	private static bool IsChatApp(string primaryId, string appName)
	{
		switch (appName)
		{
		case "Telegram":
		case "WhatsApp":
		case "Discord":
		case "Slack":
		case "Teams":
			return true;
		default:
			return false;
		}
	}

	private static string AccentForApp(string appName)
	{
		return appName switch
		{
			"Telegram" => "#38BDF8", 
			"WhatsApp" => "#34D399", 
			"Discord" => "#818CF8", 
			"Spotify" => "#22C55E", 
			"Mail" => "#60A5FA", 
			_ => "#60A5FA", 
		};
	}

	public void Dispose()
	{
		_pollTimer.Dispose();
	}
}
