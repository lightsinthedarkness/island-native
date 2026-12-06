using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using IslandNative.V2.Core;

namespace IslandNative.V2.Services;

public sealed class ShelfClipboardService
{
	public const int MaxFiles = 12;

	public const int MaxClipboard = 15;

	private static readonly JsonSerializerOptions JsonOpts = new JsonSerializerOptions
	{
		WriteIndented = true
	};

	private readonly string _persistPath;

	private readonly List<ShelfFileItem> _files = new List<ShelfFileItem>();

	private readonly List<ClipboardEntry> _clipboard = new List<ClipboardEntry>();

	private string _lastClipboardText = "";

	public IReadOnlyList<ShelfFileItem> Files => _files;

	public IReadOnlyList<ClipboardEntry> ClipboardHistory => _clipboard;

	public event Action? Changed;

	public ShelfClipboardService(string? customPersistPath = null)
	{
		_persistPath = customPersistPath ?? Path.Combine(AppSettings.DataDir, "v2-clipboard.json");
		LoadPinnedFromDisk();
	}

	public void AddFiles(IEnumerable<string> paths)
	{
		bool flag = false;
		foreach (string p in paths)
		{
			if (string.IsNullOrWhiteSpace(p) || _files.Any((ShelfFileItem f) => f.FullPath.Equals(p, StringComparison.OrdinalIgnoreCase)))
			{
				continue;
			}
			string fileName = Path.GetFileName(p);
			string text = Path.GetExtension(p).TrimStart('.').ToUpperInvariant();
			if (string.IsNullOrEmpty(text))
			{
				text = "FILE";
			}
			string sizeText = "—";
			try
			{
				if (File.Exists(p))
				{
					long length = new FileInfo(p).Length;
					sizeText = ((length < 1024) ? $"{length} B" : ((length < 1048576) ? $"{(double)length / 1024.0:0.#} KB" : $"{(double)length / 1048576.0:0.#} MB"));
				}
				else if (Directory.Exists(p))
				{
					text = "DIR";
					sizeText = "Folder";
				}
			}
			catch
			{
			}
			_files.Insert(0, new ShelfFileItem(p, fileName, text, sizeText, DateTime.Now));
			if (_files.Count > 12)
			{
				_files.RemoveAt(_files.Count - 1);
			}
			flag = true;
		}
		if (flag)
		{
			this.Changed?.Invoke();
		}
	}

	public void RecordClipboardText(string? text)
	{
		if (string.IsNullOrWhiteSpace(text))
		{
			return;
		}
		string trimmed = text.Trim();
		if (trimmed == _lastClipboardText)
		{
			return;
		}
		_lastClipboardText = trimmed;
		bool flag = _clipboard.FirstOrDefault((ClipboardEntry c) => c.Text == trimmed)?.IsPinned ?? false;
		_clipboard.RemoveAll((ClipboardEntry c) => c.Text == trimmed);
		int index = ((!flag) ? _clipboard.Count((ClipboardEntry c) => c.IsPinned) : 0);
		_clipboard.Insert(index, new ClipboardEntry(trimmed, DateTime.Now, flag));
		while (_clipboard.Count > 15)
		{
			int num = _clipboard.FindLastIndex((ClipboardEntry c) => !c.IsPinned);
			if (num < 0)
			{
				num = _clipboard.Count - 1;
			}
			_clipboard.RemoveAt(num);
		}
		if (flag)
		{
			SavePinnedToDisk();
		}
		this.Changed?.Invoke();
	}

	public bool TogglePinClipboard(string text)
	{
		if (string.IsNullOrWhiteSpace(text))
		{
			return false;
		}
		int num = _clipboard.FindIndex((ClipboardEntry c) => c.Text == text);
		if (num < 0)
		{
			return false;
		}
		ClipboardEntry clipboardEntry = _clipboard[num];
		bool flag = !clipboardEntry.IsPinned;
		_clipboard.RemoveAt(num);
		ClipboardEntry item = clipboardEntry with
		{
			IsPinned = flag
		};
		int index = ((!flag) ? _clipboard.Count((ClipboardEntry c) => c.IsPinned) : 0);
		_clipboard.Insert(index, item);
		SavePinnedToDisk();
		this.Changed?.Invoke();
		return flag;
	}

	public void ClearFiles()
	{
		if (_files.Count != 0)
		{
			_files.Clear();
			this.Changed?.Invoke();
		}
	}

	public void ClearClipboard()
	{
		if (_clipboard.Count != 0)
		{
			_clipboard.RemoveAll((ClipboardEntry c) => !c.IsPinned);
			_lastClipboardText = "";
			this.Changed?.Invoke();
		}
	}

	private void LoadPinnedFromDisk()
	{
		try
		{
			if (!File.Exists(_persistPath))
			{
				return;
			}
			List<ClipboardEntry> list = JsonSerializer.Deserialize<List<ClipboardEntry>>(File.ReadAllText(_persistPath), JsonOpts);
			if (list == null)
			{
				return;
			}
			_clipboard.Clear();
			foreach (ClipboardEntry item in list.Where((ClipboardEntry c) => c.IsPinned && !string.IsNullOrWhiteSpace(c.Text)).Take(15))
			{
				_clipboard.Add(item);
			}
		}
		catch
		{
		}
	}

	private void SavePinnedToDisk()
	{
		try
		{
			string directoryName = Path.GetDirectoryName(_persistPath);
			if (!string.IsNullOrEmpty(directoryName))
			{
				Directory.CreateDirectory(directoryName);
			}
			List<ClipboardEntry> value = _clipboard.Where((ClipboardEntry c) => c.IsPinned).ToList();
			string text = _persistPath + ".tmp";
			File.WriteAllText(text, JsonSerializer.Serialize(value, JsonOpts));
			File.Move(text, _persistPath, overwrite: true);
		}
		catch
		{
		}
	}
}
