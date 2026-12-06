using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using IslandNative.V2.Core;

namespace IslandNative.V2.Services;

public sealed class TdLibService : IDisposable
{
	private int _clientId = -1;

	private Thread? _loopThread;

	private volatile bool _stop;

	private volatile bool _paramsSent;

	private volatile bool _preferQr;

	private volatile string _authState = "";

	private readonly ManualResetEventSlim _closedSignal = new ManualResetEventSlim(initialState: false);

	private readonly string _dataDir;

	private int _apiId;

	private string _apiHash = "";

	private string _phone = "";

	private readonly Dictionary<long, (string Title, bool IsPrivate)> _chats = new Dictionary<long, (string, bool)>();

	public bool IsReady => _authState == "authorizationStateReady";

	public string AuthState => _authState;

	public string Status { get; private set; } = "belum disetel";

	public string QrLink { get; private set; } = "";

	public int ApiId => _apiId;

	public string ApiHash => _apiHash;

	public string Phone => _phone;

	public string DiagnosticSummary => $"state={(string.IsNullOrEmpty(_authState) ? "init" : _authState)} | client={_clientId} | api={_apiId}";

	public event Action<NotificationItem>? DirectMessageArrived;

	public event Action<string>? StatusChanged;

	public event Action<string>? QrLinkChanged;

	[DllImport("tdjson.dll", CallingConvention = CallingConvention.Cdecl)]
	private static extern int td_create_client_id();

	[DllImport("tdjson.dll", CallingConvention = CallingConvention.Cdecl)]
	private static extern void td_send(int clientId, byte[] request);

	[DllImport("tdjson.dll", CallingConvention = CallingConvention.Cdecl)]
	private static extern nint td_receive(double timeout);

	[DllImport("tdjson.dll", CallingConvention = CallingConvention.Cdecl)]
	private static extern nint td_execute(byte[] request);

	public TdLibService(string? customDataDir = null)
	{
		_dataDir = customDataDir ?? AppSettings.DataDir;
	}

	public static string? TryGetVersion()
	{
		try
		{
			nint num = td_execute(Encoding.UTF8.GetBytes("{\"@type\":\"getOption\",\"name\":\"version\"}\0"));
			if (num == IntPtr.Zero)
			{
				return null;
			}
			string text = Marshal.PtrToStringUTF8(num);
			if (string.IsNullOrEmpty(text))
			{
				return null;
			}
			using JsonDocument jsonDocument = JsonDocument.Parse(text);
			JsonElement value;
			return jsonDocument.RootElement.TryGetProperty("value", out value) ? value.GetString() : null;
		}
		catch
		{
			return null;
		}
	}

	public void StartFromLegacyConfig()
	{
		string path = Path.Combine(_dataDir, "config.txt");
		if (!File.Exists(path))
		{
			SetStatus("belum disetel");
			return;
		}
		try
		{
			string[] array = File.ReadAllLines(path);
			for (int i = 0; i < array.Length; i++)
			{
				string text = array[i].Trim();
				if (text.StartsWith("tg.api_id=", StringComparison.OrdinalIgnoreCase))
				{
					string text2 = text;
					int length = "tg.api_id=".Length;
					int.TryParse(text2.Substring(length, text2.Length - length).Trim(), out _apiId);
				}
				else if (text.StartsWith("tg.api_hash=", StringComparison.OrdinalIgnoreCase))
				{
					string text2 = text;
					int length = "tg.api_hash=".Length;
					_apiHash = text2.Substring(length, text2.Length - length).Trim();
				}
				else if (text.StartsWith("tg.phone=", StringComparison.OrdinalIgnoreCase))
				{
					string text2 = text;
					int length = "tg.phone=".Length;
					_phone = text2.Substring(length, text2.Length - length).Trim();
				}
			}
		}
		catch
		{
			SetStatus("galat baca config");
			return;
		}
		if (_apiId <= 0 || string.IsNullOrWhiteSpace(_apiHash))
		{
			SetStatus("belum disetel");
		}
		else
		{
			StartClient();
		}
	}

	public void BeginLogin(int apiId, string apiHash, string phone)
	{
		_preferQr = false;
		_apiId = apiId;
		_apiHash = (apiHash ?? "").Trim();
		_phone = (phone ?? "").Trim();
		SaveCredentialsToLegacyConfig();
		LogLine($"BeginLogin state={_authState} clientId={_clientId} phoneLen={_phone.Length}");
		if (_loopThread == null || !_loopThread.IsAlive || _clientId < 0)
		{
			StartClient();
		}
		else if (_authState == "authorizationStateReady")
		{
			SetStatus("siap (sudah terhubung!)");
		}
		else if (_authState == "authorizationStateWaitCode")
		{
			SendRaw("{\"@type\":\"resendAuthenticationCode\"}");
			SetStatus("mengirim ulang kode OTP ke Telegram…");
		}
		else if (_authState == "authorizationStateWaitPassword")
		{
			SetStatus("perlu sandi 2FA — masukkan sandi lalu klik Kirim 2FA");
		}
		else if (_authState == "authorizationStateWaitPhoneNumber")
		{
			if (!string.IsNullOrWhiteSpace(_phone))
			{
				SendPhoneNumber();
			}
			else
			{
				SetStatus("isi Nomor Telepon (+62…) dulu");
			}
		}
		else
		{
			SendTdlibParameters();
		}
	}

	private void SendTdlibParameters()
	{
		if (_clientId < 0 || _paramsSent || _apiId <= 0 || string.IsNullOrWhiteSpace(_apiHash))
		{
			return;
		}
		try
		{
			string text = ResolveWritableTdDir();
			LogLine("SendTdlibParameters dir=" + text);
			string json = JsonSerializer.Serialize(new Dictionary<string, object>
			{
				["@type"] = "setTdlibParameters",
				["use_test_dc"] = false,
				["database_directory"] = text,
				["files_directory"] = text,
				["database_encryption_key"] = "",
				["use_file_database"] = false,
				["use_chat_info_database"] = false,
				["use_message_database"] = false,
				["use_secret_chats"] = false,
				["api_id"] = _apiId,
				["api_hash"] = _apiHash,
				["system_language_code"] = "id",
				["device_model"] = "IslandNative",
				["system_version"] = "Windows",
				["application_version"] = "2.0.0"
			});
			_paramsSent = true;
			SendRaw(json);
			SetStatus("mengirim parameter TDLib…");
		}
		catch (Exception ex)
		{
			_paramsSent = false;
			LogLine("SendTdlibParameters Ex: " + ex.GetType().Name + ": " + ex.Message);
			SetStatus("galat init TDLib: " + ex.Message);
		}
	}

	private string ResolveWritableTdDir()
	{
		string text = Path.Combine(_dataDir, "td");
		if (TryProbeWritable(text))
		{
			return text;
		}
		string text2 = Path.Combine(Path.GetTempPath(), "IslandNative-v2-td");
		TryProbeWritable(text2);
		return text2;
	}

	private static bool TryProbeWritable(string dir)
	{
		try
		{
			Directory.CreateDirectory(dir);
			string path = Path.Combine(dir, ".write_probe");
			File.WriteAllText(path, "ok");
			File.Delete(path);
			return true;
		}
		catch
		{
			return false;
		}
	}

	public void ResetSessionAndReconnect()
	{
		LogLine("ResetSessionAndReconnect requested");
		SetStatus("mereset sesi TDLib…");
		Task.Run(delegate
		{
			try
			{
				if (_clientId >= 0)
				{
					_closedSignal.Reset();
					SendRaw("{\"@type\":\"close\"}");
					_closedSignal.Wait(2500);
				}
				_stop = true;
				_loopThread?.Join(1500);
				_clientId = -1;
				_authState = "";
				string path = Path.Combine(_dataDir, "td");
				if (Directory.Exists(path))
				{
					string[] files = Directory.GetFiles(path);
					foreach (string path2 in files)
					{
						try
						{
							File.Delete(path2);
						}
						catch
						{
						}
					}
				}
			}
			catch (Exception ex)
			{
				LogLine("reset_err=" + ex.Message);
			}
			StartClient();
		});
	}

	private void SendPhoneNumber()
	{
		LogLine("SendPhoneNumber");
		SendRaw(JsonSerializer.Serialize(new Dictionary<string, object>
		{
			["@type"] = "setAuthenticationPhoneNumber",
			["phone_number"] = _phone,
			["settings"] = new Dictionary<string, object> { ["@type"] = "phoneNumberAuthenticationSettings" }
		}));
		SetStatus("mengirim nomor ke Telegram…");
	}

	public void SubmitCode(string code)
	{
		if (string.IsNullOrWhiteSpace(code))
		{
			SetStatus("masukkan kode OTP dulu");
			return;
		}
		if (_clientId < 0)
		{
			SetStatus("TDLib belum aktif — klik Hubungkan dulu");
			return;
		}
		LogLine("SubmitCode len=" + code.Trim().Length + " state=" + _authState);
		SetStatus("memeriksa kode OTP…");
		SendRaw(JsonSerializer.Serialize(new Dictionary<string, object>
		{
			["@type"] = "checkAuthenticationCode",
			["code"] = code.Trim()
		}));
	}

	public void SubmitPassword(string password)
	{
		if (string.IsNullOrWhiteSpace(password))
		{
			SetStatus("masukkan sandi 2FA dulu");
			return;
		}
		if (_clientId < 0)
		{
			SetStatus("TDLib belum aktif — klik Hubungkan dulu");
			return;
		}
		LogLine("SubmitPassword len=" + password.Length + " state=" + _authState);
		SetStatus("memeriksa sandi 2FA…");
		SendRaw(JsonSerializer.Serialize(new Dictionary<string, object>
		{
			["@type"] = "checkAuthenticationPassword",
			["password"] = password
		}));
	}

	public void RequestQrLogin(int? apiId = null, string? apiHash = null)
	{
		if (apiId.HasValue && apiId.Value > 0)
		{
			_apiId = apiId.Value;
		}
		if (!string.IsNullOrWhiteSpace(apiHash))
		{
			_apiHash = apiHash.Trim();
		}
		if (_apiId <= 0 || string.IsNullOrWhiteSpace(_apiHash))
		{
			SetStatus("API ID dan API Hash belum diisi");
			return;
		}
		if (IsReady)
		{
			SetStatus("siap (sudah terhubung!)");
			return;
		}
		SaveCredentialsToLegacyConfig();
		_preferQr = true;
		QrLink = "";
		this.QrLinkChanged?.Invoke("");
		LogLine("RequestQrLogin state=" + _authState + " clientId=" + _clientId);
		if (_clientId < 0 || _loopThread == null || !_loopThread.IsAlive)
		{
			StartClient();
		}
		else if (_authState == "authorizationStateWaitCode")
		{
			ResetSessionAndReconnect();
		}
		else if (_authState == "authorizationStateWaitPhoneNumber" || _authState == "authorizationStateWaitPassword" || _authState == "authorizationStateWaitOtherDeviceConfirmation")
		{
			SendRaw("{\"@type\":\"requestQrCodeAuthentication\",\"other_user_ids\":[]}");
			SetStatus("meminta QR Code dari Telegram…");
		}
		else
		{
			SetStatus("menyiapkan sesi QR Code…");
		}
	}

	private void StartClient()
	{
		try
		{
			td_execute(Encoding.UTF8.GetBytes("{\"@type\":\"setLogVerbosityLevel\",\"new_verbosity_level\":1}\0"));
			_clientId = td_create_client_id();
			_stop = false;
			_paramsSent = false;
			_loopThread = new Thread(ReceiveLoop)
			{
				IsBackground = true,
				Name = "IslandNative.V2.TdLib"
			};
			_loopThread.Start();
			SendRaw("{\"@type\":\"getAuthorizationState\"}");
			SetStatus("menghubungkan…");
		}
		catch (DllNotFoundException ex)
		{
			LogLine("StartClient DllNotFound: " + ex.Message);
			SetStatus("tdjson.dll tidak ditemukan");
		}
		catch (Exception ex2)
		{
			LogLine("StartClient Ex: " + ex2.GetType().Name + ": " + ex2.Message);
			SetStatus("galat: " + ex2.Message);
		}
	}

	private void SaveCredentialsToLegacyConfig()
	{
		try
		{
			Directory.CreateDirectory(_dataDir);
			string path = Path.Combine(_dataDir, "config.txt");
			List<string> lines = (File.Exists(path) ? File.ReadAllLines(path).ToList() : new List<string>());
			Upsert("tg.api_id", _apiId.ToString());
			Upsert("tg.api_hash", _apiHash);
			Upsert("tg.phone", _phone);
			File.WriteAllLines(path, lines);
			void Upsert(string key, string val)
			{
				int num = lines.FindIndex((string l) => l.StartsWith(key + "=", StringComparison.OrdinalIgnoreCase));
				if (num >= 0)
				{
					lines[num] = key + "=" + val;
				}
				else
				{
					lines.Add(key + "=" + val);
				}
			}
		}
		catch
		{
		}
	}

	public Task<bool> SendTextAsync(long chatId, string text)
	{
		if (_clientId < 0 || !IsReady || chatId == 0L || string.IsNullOrWhiteSpace(text))
		{
			return Task.FromResult(result: false);
		}
		return Task.Run(delegate
		{
			try
			{
				string json = JsonSerializer.Serialize(new Dictionary<string, object>
				{
					["@type"] = "sendMessage",
					["chat_id"] = chatId,
					["input_message_content"] = new Dictionary<string, object>
					{
						["@type"] = "inputMessageText",
						["text"] = new Dictionary<string, object>
						{
							["@type"] = "formattedText",
							["text"] = text.Trim()
						}
					}
				});
				SendRaw(json);
				return true;
			}
			catch
			{
				return false;
			}
		});
	}

	private void ReceiveLoop()
	{
		while (!_stop)
		{
			try
			{
				nint num = td_receive(0.5);
				if (num != IntPtr.Zero)
				{
					string text = Marshal.PtrToStringUTF8(num);
					if (!string.IsNullOrEmpty(text))
					{
						HandleUpdate(text);
					}
				}
			}
			catch (Exception ex)
			{
				LogLine("ReceiveLoop Ex: " + ex.GetType().Name + ": " + ex.Message);
				if (_stop)
				{
					break;
				}
				Thread.Sleep(250);
			}
		}
	}

	private void HandleUpdate(string json)
	{
		using JsonDocument jsonDocument = JsonDocument.Parse(json);
		JsonElement rootElement = jsonDocument.RootElement;
		if ((rootElement.TryGetProperty("@client_id", out var value) && value.TryGetInt32(out var value2) && value2 != _clientId) || !rootElement.TryGetProperty("@type", out var value3))
		{
			return;
		}
		string text = value3.GetString();
		JsonElement value7;
		JsonElement value8;
		JsonElement value14;
		if (text == "updateAuthorizationState" && rootElement.TryGetProperty("authorization_state", out var value4))
		{
			JsonElement value5;
			string text2 = (_authState = (value4.TryGetProperty("@type", out value5) ? (value5.GetString() ?? "") : ""));
			LogLine("auth=" + text2);
			switch (text2)
			{
			case "authorizationStateWaitTdlibParameters":
				SendTdlibParameters();
				break;
			case "authorizationStateWaitPhoneNumber":
				if (_preferQr)
				{
					SendRaw("{\"@type\":\"requestQrCodeAuthentication\",\"other_user_ids\":[]}");
					SetStatus("meminta QR Code dari Telegram…");
				}
				else
				{
					SetStatus("siap login — klik 'Login via QR Code' atau 'Hubungkan'");
				}
				break;
			case "authorizationStateWaitOtherDeviceConfirmation":
			{
				QrLink = (value4.TryGetProperty("link", out var value6) ? (value6.GetString() ?? "") : "");
				this.QrLinkChanged?.Invoke(QrLink);
				SetStatus("Scan QR di HP: Telegram → Pengaturan → Perangkat → Tautkan");
				break;
			}
			case "authorizationStateReady":
				_preferQr = false;
				QrLink = "";
				this.QrLinkChanged?.Invoke("");
				SendRaw("{\"@type\":\"loadChats\",\"limit\":50}");
				SetStatus("siap");
				break;
			case "authorizationStateWaitCode":
				SetStatus("perlu kode OTP — cek chat Telegram dari 'Telegram'");
				break;
			case "authorizationStateWaitPassword":
				SetStatus("perlu sandi 2FA — masukkan sandi lalu klik Kirim 2FA");
				break;
			case "authorizationStateClosed":
				_closedSignal.Set();
				break;
			}
		}
		else if (text == "error" && rootElement.TryGetProperty("message", out value7))
		{
			string text3 = value7.GetString() ?? "";
			LogLine("error=" + text3);
			SetStatus("galat: " + text3);
		}
		else if (text == "updateNewChat" && rootElement.TryGetProperty("chat", out value8))
		{
			if (value8.TryGetProperty("id", out var value9) && value9.TryGetInt64(out var value10))
			{
				JsonElement value11;
				string item = (value8.TryGetProperty("title", out value11) ? (value11.GetString() ?? "Telegram") : "Telegram");
				JsonElement value12;
				JsonElement value13;
				bool item2 = value8.TryGetProperty("type", out value12) && value12.TryGetProperty("@type", out value13) && value13.GetString() == "chatTypePrivate";
				_chats[value10] = (item, item2);
			}
		}
		else if (text == "updateNewMessage" && rootElement.TryGetProperty("message", out value14))
		{
			NotificationItem notificationItem = ParseIncomingPrivateMessage(value14, _chats, DateTimeOffset.UtcNow.ToUnixTimeSeconds());
			if (notificationItem != null)
			{
				this.DirectMessageArrived?.Invoke(notificationItem);
			}
		}
	}

	public static NotificationItem? ParseIncomingPrivateMessage(JsonElement msg, IReadOnlyDictionary<long, (string Title, bool IsPrivate)> knownChats, long? nowUnixSeconds = null)
	{
		if (msg.TryGetProperty("is_outgoing", out var value) && value.GetBoolean())
		{
			return null;
		}
		if (!msg.TryGetProperty("chat_id", out var value2) || !value2.TryGetInt64(out var value3))
		{
			return null;
		}
		if (msg.TryGetProperty("is_channel_post", out var value4) && value4.GetBoolean())
		{
			return null;
		}
		if (nowUnixSeconds.HasValue && msg.TryGetProperty("date", out var value5) && value5.TryGetInt64(out var value6) && value6 > 0 && Math.Abs(nowUnixSeconds.Value - value6) > 120)
		{
			return null;
		}
		JsonElement value7;
		bool flag = msg.TryGetProperty("contains_unread_mention", out value7) && value7.GetBoolean();
		(string, bool) value8;
		bool flag2 = knownChats.TryGetValue(value3, out value8);
		if (!(flag2 ? value8.Item2 : (value3 > 0)) && !flag)
		{
			return null;
		}
		if (value3 == 777000)
		{
			return null;
		}
		object obj;
		if (flag2)
		{
			(obj, _) = value8;
		}
		else
		{
			obj = "Telegram";
		}
		string text = (string)obj;
		if (TelegramUiaService.IsBotName(text))
		{
			return null;
		}
		string text2 = "";
		if (msg.TryGetProperty("content", out var value9) && value9.TryGetProperty("@type", out var value10))
		{
			string text3 = value10.GetString();
			if (text3 == "messageText" && value9.TryGetProperty("text", out var value11) && value11.TryGetProperty("text", out var value12))
			{
				text2 = value12.GetString() ?? "";
			}
			else
			{
				switch (text3)
				{
				case "messagePhoto":
					text2 = "[Foto]";
					break;
				case "messageVoiceNote":
					text2 = "[Pesan Suara]";
					break;
				case "messageSticker":
					text2 = "[Stiker]";
					break;
				default:
					return null;
				}
			}
		}
		if (string.IsNullOrWhiteSpace(text2))
		{
			return null;
		}
		return new NotificationItem("td_" + value3 + "_" + DateTime.UtcNow.Ticks, "Telegram", text, text2, DateTime.Now, IsChat: true, "#38BDF8", value3);
	}

	private void SendRaw(string json)
	{
		if (_clientId >= 0)
		{
			byte[] bytes = Encoding.UTF8.GetBytes(json + "\0");
			td_send(_clientId, bytes);
		}
	}

	private void SetStatus(string status)
	{
		Status = status;
		this.StatusChanged?.Invoke(status);
	}

	private void LogLine(string line)
	{
		try
		{
			Directory.CreateDirectory(_dataDir);
			File.AppendAllText(Path.Combine(_dataDir, "v2-tdlib.log"), $"{DateTime.Now:HH:mm:ss} {line}{Environment.NewLine}");
		}
		catch
		{
		}
	}

	public void Dispose()
	{
		_stop = true;
		try
		{
			if (_clientId >= 0)
			{
				SendRaw("{\"@type\":\"close\"}");
			}
			_loopThread?.Join(800);
		}
		catch
		{
		}
	}
}
