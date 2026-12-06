using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Net.Http;
using System.Text.Json;
using System.Threading.Tasks;
using IslandNative.V2.Core;

namespace IslandNative.V2.Services;

public sealed class WeatherTodoService
{
	private static readonly HttpClient Http = new HttpClient
	{
		Timeout = TimeSpan.FromSeconds(4.5)
	};

	private static readonly JsonSerializerOptions JsonOpts = new JsonSerializerOptions
	{
		WriteIndented = true
	};

	private readonly string _todoPath;

	private readonly List<TodoItem> _todos = new List<TodoItem>();

	private readonly object _lock = new object();

	private bool _fetchingWeather;

	public WeatherSnapshot Weather { get; private set; } = new WeatherSnapshot(Available: false, 0.0, "Memuat cuaca…", "Jakarta", DateTime.MinValue);

	public IReadOnlyList<TodoItem> Todos
	{
		get
		{
			lock (_lock)
			{
				return _todos.ToList();
			}
		}
	}

	public event Action? Changed;

	public WeatherTodoService(string? customTodoPath = null)
	{
		_todoPath = customTodoPath ?? Path.Combine(AppSettings.DataDir, "v2-todos.json");
		LoadTodos();
	}

	public static string DescribeWmoCode(int code)
	{
		switch (code)
		{
		case 0:
			return "Cerah";
		case 1:
		case 2:
			return "Cerah Berawan";
		case 3:
			return "Berawan";
		case 45:
		case 48:
			return "Berkabut";
		case 51:
		case 53:
		case 55:
			return "Gerimis";
		case 61:
		case 63:
			return "Hujan Ringan";
		case 65:
			return "Hujan Lebat";
		case 80:
		case 81:
		case 82:
			return "Hujan Lokal";
		case 95:
		case 96:
		case 99:
			return "Badai Petir";
		default:
			return "Berawan";
		}
	}

	public async Task RefreshWeatherAsync(bool force = false)
	{
		if (_fetchingWeather || (!force && Weather.Available && (DateTime.UtcNow - Weather.FetchedAtUtc).TotalMinutes < 30.0))
		{
			return;
		}
		_fetchingWeather = true;
		try
		{
			double lat = -6.2088;
			double lon = 106.8456;
			string city = "Jakarta";
			try
			{
				using HttpRequestMessage locReq = new HttpRequestMessage(HttpMethod.Get, "https://ipapi.co/json/");
				locReq.Headers.UserAgent.ParseAdd("IslandNativeV2/2.0");
				using HttpResponseMessage locResp = await Http.SendAsync(locReq);
				if (locResp.IsSuccessStatusCode)
				{
					using JsonDocument jsonDocument = JsonDocument.Parse(await locResp.Content.ReadAsStringAsync());
					JsonElement rootElement = jsonDocument.RootElement;
					if (rootElement.TryGetProperty("latitude", out var value) && value.TryGetDouble(out var value2) && rootElement.TryGetProperty("longitude", out var value3) && value3.TryGetDouble(out var value4))
					{
						lat = value2;
						lon = value4;
					}
					if (rootElement.TryGetProperty("city", out var value5) && !string.IsNullOrWhiteSpace(value5.GetString()))
					{
						city = value5.GetString();
					}
				}
			}
			catch
			{
			}
			string requestUri = string.Format(CultureInfo.InvariantCulture, "https://api.open-meteo.com/v1/forecast?latitude={0:0.####}&longitude={1:0.####}&current_weather=true", lat, lon);
			using HttpResponseMessage wResp = await Http.GetAsync(requestUri);
			if (!wResp.IsSuccessStatusCode)
			{
				if (!Weather.Available)
				{
					Weather = new WeatherSnapshot(Available: false, 0.0, "Cuaca offline", city, DateTime.UtcNow);
				}
				return;
			}
			using JsonDocument jsonDocument2 = JsonDocument.Parse(await wResp.Content.ReadAsStringAsync());
			if (jsonDocument2.RootElement.TryGetProperty("current_weather", out var value6))
			{
				JsonElement value7;
				double tempC = (value6.TryGetProperty("temperature", out value7) ? value7.GetDouble() : 0.0);
				JsonElement value8;
				int code = (value6.TryGetProperty("weathercode", out value8) ? value8.GetInt32() : 0);
				Weather = new WeatherSnapshot(Available: true, tempC, DescribeWmoCode(code), city, DateTime.UtcNow);
			}
		}
		catch
		{
			if (!Weather.Available)
			{
				Weather = new WeatherSnapshot(Available: false, 0.0, "Cuaca offline", "Lokal", DateTime.UtcNow);
			}
		}
		finally
		{
			_fetchingWeather = false;
			this.Changed?.Invoke();
		}
	}

	public TodoItem AddTodo(string text)
	{
		string text2 = (text ?? "").Trim();
		if (string.IsNullOrEmpty(text2))
		{
			throw new ArgumentException("Todo text cannot be empty", "text");
		}
		TodoItem todoItem = new TodoItem(Guid.NewGuid().ToString("N").Substring(0, 8), text2, Done: false, DateTime.Now);
		lock (_lock)
		{
			_todos.Insert(0, todoItem);
			if (_todos.Count > 24)
			{
				_todos.RemoveRange(24, _todos.Count - 24);
			}
		}
		SaveTodos();
		this.Changed?.Invoke();
		return todoItem;
	}

	public bool ToggleTodo(string id)
	{
		bool flag = false;
		lock (_lock)
		{
			int num = _todos.FindIndex((TodoItem t) => t.Id == id);
			if (num >= 0)
			{
				TodoItem todoItem = _todos[num];
				_todos[num] = todoItem with
				{
					Done = !todoItem.Done
				};
				flag = true;
			}
		}
		if (flag)
		{
			SaveTodos();
			this.Changed?.Invoke();
		}
		return flag;
	}

	public bool RemoveTodo(string id)
	{
		bool flag;
		lock (_lock)
		{
			flag = _todos.RemoveAll((TodoItem t) => t.Id == id) > 0;
		}
		if (flag)
		{
			SaveTodos();
			this.Changed?.Invoke();
		}
		return flag;
	}

	public void ClearDone()
	{
		bool flag;
		lock (_lock)
		{
			flag = _todos.RemoveAll((TodoItem t) => t.Done) > 0;
		}
		if (flag)
		{
			SaveTodos();
			this.Changed?.Invoke();
		}
	}

	private void LoadTodos()
	{
		try
		{
			if (!File.Exists(_todoPath))
			{
				return;
			}
			List<TodoItem> list = JsonSerializer.Deserialize<List<TodoItem>>(File.ReadAllText(_todoPath), JsonOpts);
			if (list == null)
			{
				return;
			}
			lock (_lock)
			{
				_todos.Clear();
				_todos.AddRange(list.Take(24));
			}
		}
		catch
		{
		}
	}

	private void SaveTodos()
	{
		try
		{
			string directoryName = Path.GetDirectoryName(_todoPath);
			if (!string.IsNullOrEmpty(directoryName))
			{
				Directory.CreateDirectory(directoryName);
			}
			List<TodoItem> value;
			lock (_lock)
			{
				value = _todos.ToList();
			}
			string text = _todoPath + ".tmp";
			File.WriteAllText(text, JsonSerializer.Serialize(value, JsonOpts));
			File.Move(text, _todoPath, overwrite: true);
		}
		catch
		{
		}
	}
}
