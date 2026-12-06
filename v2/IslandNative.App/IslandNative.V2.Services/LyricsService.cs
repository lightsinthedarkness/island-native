using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Net.Http;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Threading.Tasks;

namespace IslandNative.V2.Services;

public sealed class LyricsService
{
	private static readonly HttpClient Http = new HttpClient
	{
		Timeout = TimeSpan.FromSeconds(5L)
	};

	private static readonly Regex LrcRegex = new Regex("\\[(\\d+):(\\d+(?:\\.\\d+)?)\\]\\s*(.*)", RegexOptions.Compiled);

	private string _currentKey = "";

	private List<LyricLine> _lines = new List<LyricLine>();

	public string CurrentLineFor(TimeSpan position)
	{
		List<LyricLine> lines = _lines;
		if (lines.Count == 0)
		{
			return "";
		}
		string result = "";
		foreach (LyricLine item in lines)
		{
			if (item.Time <= position)
			{
				result = item.Text;
				continue;
			}
			break;
		}
		return result;
	}

	public async Task EnsureLyricsAsync(string title, string artist)
	{
		if (string.IsNullOrWhiteSpace(title))
		{
			_lines = new List<LyricLine>();
			_currentKey = "";
			return;
		}
		string text = title + "|" + artist;
		if (text == _currentKey)
		{
			return;
		}
		_currentKey = text;
		_lines = new List<LyricLine>();
		try
		{
			string requestUri = "https://lrclib.net/api/get?track_name=" + Uri.EscapeDataString(title) + "&artist_name=" + Uri.EscapeDataString(artist ?? "");
			using HttpResponseMessage resp = await Http.GetAsync(requestUri);
			if (!resp.IsSuccessStatusCode)
			{
				return;
			}
			using JsonDocument jsonDocument = JsonDocument.Parse(await resp.Content.ReadAsStringAsync());
			if (jsonDocument.RootElement.TryGetProperty("syncedLyrics", out var value) && value.ValueKind == JsonValueKind.String)
			{
				_lines = ParseLrc(value.GetString() ?? "");
			}
		}
		catch
		{
		}
	}

	public static List<LyricLine> ParseLrc(string lrc)
	{
		List<LyricLine> list = new List<LyricLine>();
		string[] array = lrc.Split('\n');
		foreach (string text in array)
		{
			Match match = LrcRegex.Match(text.Trim());
			if (match.Success && int.TryParse(match.Groups[1].Value, out var result) && double.TryParse(match.Groups[2].Value, CultureInfo.InvariantCulture, out var result2))
			{
				string text2 = match.Groups[3].Value.Trim();
				if (!string.IsNullOrEmpty(text2))
				{
					list.Add(new LyricLine(TimeSpan.FromSeconds((double)(result * 60) + result2), text2));
				}
			}
		}
		return list.OrderBy((LyricLine l) => l.Time).ToList();
	}
}
