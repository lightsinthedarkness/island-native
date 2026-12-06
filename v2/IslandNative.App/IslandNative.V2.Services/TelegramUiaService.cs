using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Automation;
using IslandNative.V2.Core;

namespace IslandNative.V2.Services;

public sealed class TelegramUiaService : IDisposable
{
	public sealed record ParsedChatRow(string ChatType, string ChatName, string SenderName, string Preview, int UnreadCount, bool HasMention, bool IsMuted);

	public const int MaxTrackedChats = 1000;

	private static readonly Regex UnreadRegex = new Regex("(\\d+)\\s+new\\s+messages?", RegexOptions.IgnoreCase | RegexOptions.Compiled);

	private static readonly Regex TimestampRegex = new Regex("^(\\d{1,2}:\\d{2}(\\s*[AP]M)?|Yesterday|Today|Kemarin|Hari ini|Mon|Tue|Wed|Thu|Fri|Sat|Sun|\\d{1,2}[./-]\\d{1,2}([./-]\\d{2,4})?)$", RegexOptions.IgnoreCase | RegexOptions.Compiled);

	private readonly Func<bool> _isTdReady;

	private readonly Timer _pollTimer;

	private readonly Dictionary<string, (int Badge, bool Mentioned)> _seenChats = new Dictionary<string, (int, bool)>(StringComparer.OrdinalIgnoreCase);

	private bool _primed;

	private bool _busy;

	public event Action<NotificationItem>? ChatNotificationArrived;

	public TelegramUiaService(Func<bool> isTdReady)
	{
		_isTdReady = isTdReady;
		_pollTimer = new Timer(delegate
		{
			PollOnSta();
		}, null, TimeSpan.FromSeconds(2L), TimeSpan.FromSeconds(2L));
	}

	public static bool IsBotName(string? name)
	{
		if (string.IsNullOrWhiteSpace(name))
		{
			return false;
		}
		string text = name.Trim().ToLowerInvariant();
		if (!text.EndsWith("bot") && !text.Contains("_bot"))
		{
			if (text.StartsWith("@"))
			{
				return text.EndsWith("bot");
			}
			return false;
		}
		return true;
	}

	public static bool IsTimestampToken(string? token)
	{
		if (!string.IsNullOrWhiteSpace(token))
		{
			return TimestampRegex.IsMatch(token.Trim());
		}
		return false;
	}

	public static ParsedChatRow? ParseChatRow(string rawRowName)
	{
		string text = (rawRowName ?? "").Replace("\u200e", "").Replace("\u200f", "").Trim();
		if (string.IsNullOrEmpty(text))
		{
			return null;
		}
		string[] array = (from p in text.Split(',')
			select p.Trim() into p
			where !string.IsNullOrEmpty(p)
			select p).ToArray();
		if (array.Length < 2)
		{
			return null;
		}
		string chatType = array[0];
		string text2 = array[1];
		bool hasMention = array.Any((string p) => p.Equals("Mentioned", StringComparison.OrdinalIgnoreCase) || p.Contains("Mentioned", StringComparison.OrdinalIgnoreCase));
		bool isMuted = array.Any((string p) => p.Equals("Muted", StringComparison.OrdinalIgnoreCase));
		Match match = UnreadRegex.Match(text);
		int result;
		int unreadCount = ((match.Success && int.TryParse(match.Groups[1].Value, out result)) ? result : 0);
		string text3 = "";
		for (int num = array.Length - 1; num >= 2; num--)
		{
			string text4 = array[num];
			if (!IsTimestampToken(text4) && !UnreadRegex.IsMatch(text4) && !text4.Equals("Mentioned", StringComparison.OrdinalIgnoreCase) && !text4.Equals("Muted", StringComparison.OrdinalIgnoreCase) && !text4.Equals("Pinned", StringComparison.OrdinalIgnoreCase) && !text4.Equals("Draft", StringComparison.OrdinalIgnoreCase))
			{
				text3 = text4;
				break;
			}
		}
		string senderName = text2;
		if (!string.IsNullOrEmpty(text3) && text3.Contains(':') && !IsTimestampToken(text3))
		{
			int num2 = text3.IndexOf(':');
			string text5 = text3.Substring(0, num2).Trim();
			string text6 = text3;
			int result2 = num2 + 1;
			string text7 = text6.Substring(result2, text6.Length - result2).Trim();
			if (!string.IsNullOrEmpty(text5) && !int.TryParse(text5, out result2) && !string.IsNullOrEmpty(text7))
			{
				senderName = text5;
				text3 = text7;
			}
		}
		return new ParsedChatRow(chatType, text2, senderName, string.IsNullOrWhiteSpace(text3) ? "Pesan baru" : text3, unreadCount, hasMention, isMuted);
	}

	public static bool QualifiesForChatBanner(string chatName, string chatType, string senderName, bool hasMentionBadge, bool skipPrivate)
	{
		if (chatType.Equals("Bot", StringComparison.OrdinalIgnoreCase))
		{
			return false;
		}
		if (IsBotName(chatName) || IsBotName(senderName))
		{
			return false;
		}
		if (chatType.Equals("Channel", StringComparison.OrdinalIgnoreCase))
		{
			return false;
		}
		if (chatName.Equals("Saved Messages", StringComparison.OrdinalIgnoreCase))
		{
			return false;
		}
		bool flag = chatType.Equals("Group", StringComparison.OrdinalIgnoreCase);
		if (chatType.Equals("Chat", StringComparison.OrdinalIgnoreCase) || chatType.Equals("Private", StringComparison.OrdinalIgnoreCase) || chatType.Equals("User", StringComparison.OrdinalIgnoreCase))
		{
			return !skipPrivate;
		}
		if (flag)
		{
			return hasMentionBadge;
		}
		return false;
	}

	public Task<bool> TrySendReplyAsync(string chatName, string replyText)
	{
		if (string.IsNullOrWhiteSpace(replyText))
		{
			return Task.FromResult(result: false);
		}
		TaskCompletionSource<bool> tcs = new TaskCompletionSource<bool>();
		Thread thread = new Thread((ThreadStart)delegate
		{
			try
			{
				tcs.TrySetResult(TrySendViaUiaCore(chatName, replyText));
			}
			catch
			{
				tcs.TrySetResult(result: false);
			}
		});
		thread.SetApartmentState(ApartmentState.STA);
		thread.IsBackground = true;
		thread.Start();
		return tcs.Task;
	}

	private void PollOnSta()
	{
		if (_busy)
		{
			return;
		}
		_busy = true;
		Thread thread = new Thread((ThreadStart)delegate
		{
			try
			{
				ScanTelegramChats();
			}
			catch
			{
			}
			finally
			{
				_busy = false;
			}
		});
		thread.SetApartmentState(ApartmentState.STA);
		thread.IsBackground = true;
		thread.Start();
	}

	private void ScanTelegramChats()
	{
		Process process = Process.GetProcessesByName("Telegram").FirstOrDefault((Process p) => p.MainWindowHandle != IntPtr.Zero);
		if (process == null)
		{
			return;
		}
		AutomationElement automationElement = AutomationElement.FromHandle(process.MainWindowHandle);
		if (automationElement == null)
		{
			return;
		}
		AutomationElement automationElement2 = automationElement.FindFirst(TreeScope.Descendants, new PropertyCondition(AutomationElement.NameProperty, "Chats"));
		if (automationElement2 == null)
		{
			return;
		}
		AutomationElementCollection automationElementCollection = automationElement2.FindAll(TreeScope.Children, Condition.TrueCondition);
		if (automationElementCollection == null || automationElementCollection.Count == 0)
		{
			return;
		}
		bool skipPrivate = _isTdReady();
		int num = Math.Min(automationElementCollection.Count, 60);
		for (int num2 = 0; num2 < num; num2++)
		{
			ParsedChatRow parsed = ParseChatRow(automationElementCollection[num2].Current.Name ?? "");
			if (parsed == null)
			{
				continue;
			}
			(int, bool) value;
			bool flag = _seenChats.TryGetValue(parsed.ChatName, out value);
			_seenChats[parsed.ChatName] = (parsed.UnreadCount, parsed.HasMention);
			if (_seenChats.Count > 1000)
			{
				string text = _seenChats.Keys.FirstOrDefault((string k) => !k.Equals(parsed.ChatName, StringComparison.OrdinalIgnoreCase));
				if (text != null)
				{
					_seenChats.Remove(text);
				}
			}
			if (!_primed || parsed.IsMuted)
			{
				continue;
			}
			bool num3;
			if (!flag)
			{
				num3 = parsed.UnreadCount == 1;
			}
			else
			{
				if (parsed.UnreadCount > value.Item1)
				{
					goto IL_01e6;
				}
				if (!parsed.HasMention)
				{
					continue;
				}
				num3 = !value.Item2;
			}
			if (!num3)
			{
				continue;
			}
			goto IL_01e6;
			IL_01e6:
			if (QualifiesForChatBanner(parsed.ChatName, parsed.ChatType, parsed.SenderName, parsed.HasMention, skipPrivate))
			{
				this.ChatNotificationArrived?.Invoke(new NotificationItem("uia_" + parsed.ChatName + "_" + parsed.UnreadCount, "Telegram", parsed.ChatName, parsed.Preview, DateTime.Now, IsChat: true, "#38BDF8", 0L));
				break;
			}
		}
		_primed = true;
	}

	private static bool TrySendViaUiaCore(string chatName, string replyText)
	{
		Process process = Process.GetProcessesByName("Telegram").FirstOrDefault((Process p) => p.MainWindowHandle != IntPtr.Zero);
		if (process == null)
		{
			return false;
		}
		AutomationElement automationElement = AutomationElement.FromHandle(process.MainWindowHandle);
		if (automationElement == null)
		{
			return false;
		}
		if (!string.IsNullOrWhiteSpace(chatName))
		{
			AutomationElement automationElement2 = automationElement.FindFirst(TreeScope.Descendants, new PropertyCondition(AutomationElement.NameProperty, "Chats"));
			if (automationElement2 != null)
			{
				AutomationElementCollection automationElementCollection = automationElement2.FindAll(TreeScope.Children, Condition.TrueCondition);
				for (int num = 0; num < Math.Min(automationElementCollection.Count, 40); num++)
				{
					if ((automationElementCollection[num].Current.Name ?? "").Replace("\u200e", "").Contains(chatName, StringComparison.OrdinalIgnoreCase))
					{
						object patternObject2;
						if (automationElementCollection[num].TryGetCurrentPattern(InvokePattern.Pattern, out var patternObject))
						{
							((InvokePattern)patternObject).Invoke();
						}
						else if (automationElementCollection[num].TryGetCurrentPattern(SelectionItemPattern.Pattern, out patternObject2))
						{
							((SelectionItemPattern)patternObject2).Select();
						}
						Thread.Sleep(180);
						break;
					}
				}
			}
		}
		AutomationElement automationElement3 = automationElement.FindFirst(TreeScope.Descendants, new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Edit));
		if (automationElement3 == null || !automationElement3.TryGetCurrentPattern(ValuePattern.Pattern, out var patternObject3))
		{
			return false;
		}
		((ValuePattern)patternObject3).SetValue(replyText.Trim());
		Thread.Sleep(120);
		AutomationElement automationElement4 = automationElement.FindFirst(TreeScope.Descendants, new AndCondition(new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Button), new PropertyCondition(AutomationElement.NameProperty, "Send")));
		if (automationElement4 != null && automationElement4.TryGetCurrentPattern(InvokePattern.Pattern, out var patternObject4))
		{
			((InvokePattern)patternObject4).Invoke();
			return true;
		}
		return false;
	}

	public void Dispose()
	{
		_pollTimer.Dispose();
	}
}
