using System;
using System.Collections.Generic;
using System.Data;
using System.Globalization;
using System.IO;
using System.Linq;

namespace IslandNative.V2.Services;

public static class CommandPaletteService
{
	private static readonly (string Keyword, string Title, string Subtitle, string Badge, CommandKind Kind, string Payload)[] BuiltIns = new(string, string, string, string, CommandKind, string)[16]
	{
		("snip", "Screenshot Cepat (Snipping Tool)", "Ambil tangkapan layar Windows", "AKSI", CommandKind.RunSystemAction, "snip"),
		("screenshot", "Screenshot Cepat (Snipping Tool)", "Ambil tangkapan layar Windows", "AKSI", CommandKind.RunSystemAction, "snip"),
		("mic", "Mute / Unmute Mikrofon", "Matikan atau nyalakan mikrofon utama Windows", "PRIVASI", CommandKind.RunSystemAction, "mic"),
		("mute", "Mute / Unmute Audio", "Matikan atau nyalakan suara sistem", "AUDIO", CommandKind.ToggleMute, ""),
		("taskbar", "Toggle Taskbar Windows", "Tampilkan atau sembunyikan taskbar bawah", "SISTEM", CommandKind.RunSystemAction, "taskbar"),
		("settings", "Buka Pengaturan IslandNative v2", "Tema, Mode Dock, Notifikasi, Auto-Start", "APP", CommandKind.RunSystemAction, "settings"),
		("pengaturan", "Buka Pengaturan IslandNative v2", "Tema, Mode Dock, Notifikasi, Auto-Start", "APP", CommandKind.RunSystemAction, "settings"),
		("media", "Buka Panel Media", "Kontrol pemutar musik & lirik", "PANEL", CommandKind.OpenPanel, "1"),
		("sistem", "Buka Panel Sistem & Control Center", "CPU, GPU, RAM, Volume & Kecerahan", "PANEL", CommandKind.OpenPanel, "2"),
		("fokus", "Buka Focus Timer", "Mulai sesi Pomodoro 25 menit", "PANEL", CommandKind.OpenPanel, "3"),
		("shelf", "Buka File Shelf & Clipboard", "Riwayat file & teks tersalin", "PANEL", CommandKind.OpenPanel, "4"),
		("kalender", "Buka Kalender, Cuaca & To-Do", "Tanggal, cuaca lokal & daftar tugas", "PANEL", CommandKind.OpenPanel, "5"),
		("tray", "Buka Panel Tray & Notifikasi", "Riwayat notif & ikon tray Windows", "PANEL", CommandKind.OpenPanel, "6"),
		("notepad", "Buka Notepad", "Editor teks cepat Windows", "APP", CommandKind.LaunchApp, "notepad.exe"),
		("calc", "Buka Kalkulator Windows", "Aplikasi kalkulator sistem", "APP", CommandKind.LaunchApp, "calc.exe"),
		("terminal", "Buka Windows Terminal", "Shell PowerShell / Command Prompt", "APP", CommandKind.LaunchApp, "wt.exe")
	};

	public static bool TryEvaluateMath(string raw, out string formatted)
	{
		formatted = "";
		if (string.IsNullOrWhiteSpace(raw))
		{
			return false;
		}
		string text = raw.Trim();
		string text2;
		if (text.StartsWith('='))
		{
			text2 = text;
			text = text2.Substring(1, text2.Length - 1).Trim();
		}
		if (text.Length == 0 || text.Length > 64)
		{
			return false;
		}
		bool flag = false;
		bool flag2 = false;
		text2 = text;
		bool flag3;
		foreach (char c in text2)
		{
			if (char.IsDigit(c))
			{
				flag = true;
				continue;
			}
			switch (c)
			{
			case '%':
			case '*':
			case '+':
			case '-':
			case '/':
				flag3 = true;
				break;
			default:
				flag3 = false;
				break;
			}
			if (flag3)
			{
				flag2 = true;
				continue;
			}
			switch (c)
			{
			case ' ':
			case '(':
			case ')':
			case '.':
				flag3 = true;
				break;
			default:
				flag3 = false;
				break;
			}
			if (!flag3)
			{
				return false;
			}
		}
		if (!flag || !flag2)
		{
			return false;
		}
		try
		{
			DataTable dataTable = new DataTable();
			try
			{
				object obj = dataTable.Compute(text, null);
				if (obj == null || obj == DBNull.Value)
				{
					flag3 = false;
				}
				else
				{
					double num = Convert.ToDouble(obj, CultureInfo.InvariantCulture);
					if (double.IsNaN(num) || double.IsInfinity(num))
					{
						flag3 = false;
					}
					else
					{
						formatted = ((Math.Abs(num - Math.Round(num)) < 1E-09) ? ((long)Math.Round(num)).ToString(CultureInfo.InvariantCulture) : Math.Round(num, 4).ToString("0.####", CultureInfo.InvariantCulture));
						flag3 = true;
					}
				}
			}
			finally
			{
				((IDisposable)dataTable)?.Dispose();
			}
		}
		catch
		{
			flag3 = false;
		}
		return flag3;
	}

	public static List<CommandResult> Evaluate(string rawQuery, IReadOnlyList<DockAppItem> apps)
	{
		List<CommandResult> list = new List<CommandResult>();
		string text = (rawQuery ?? "").Trim();
		if (string.IsNullOrEmpty(text))
		{
			list.Add(new CommandResult("Screenshot Cepat (Snipping Tool)", "Ambil tangkapan layar Windows · ketik 'snip'", "AKSI", CommandKind.RunSystemAction, "snip"));
			list.Add(new CommandResult("Buka Panel Sistem & Control Center", "Atur Volume, Kecerahan & pantau CPU/GPU/RAM", "PANEL", CommandKind.OpenPanel, "2"));
			list.Add(new CommandResult("Buka Kalender, Cuaca & To-Do", "Ketik 'todo <tugas>' untuk tambah tugas cepat", "PANEL", CommandKind.OpenPanel, "5"));
			list.Add(new CommandResult("Toggle Taskbar Windows", "Sembunyikan / tampilkan taskbar (Ctrl+Alt+T)", "SISTEM", CommandKind.RunSystemAction, "taskbar"));
			return list;
		}
		if (text.StartsWith("todo ", StringComparison.OrdinalIgnoreCase) || text.StartsWith("t ", StringComparison.OrdinalIgnoreCase))
		{
			int num = text.IndexOf(' ');
			string text2 = text;
			int num2 = num + 1;
			string text3 = text2.Substring(num2, text2.Length - num2).Trim();
			if (!string.IsNullOrWhiteSpace(text3))
			{
				list.Add(new CommandResult("Tambah To-Do: " + text3, "Simpan ke daftar tugas di panel Kalender", "TO-DO", CommandKind.AddTodo, text3));
				return list;
			}
		}
		if (text.StartsWith("vol ", StringComparison.OrdinalIgnoreCase) || text.StartsWith("volume ", StringComparison.OrdinalIgnoreCase))
		{
			int num3 = text.IndexOf(' ');
			string text2 = text;
			int num2 = num3 + 1;
			if (int.TryParse(text2.Substring(num2, text2.Length - num2).Trim().TrimEnd('%'), out var result))
			{
				int value = Math.Clamp(result, 0, 100);
				list.Add(new CommandResult($"Atur Volume ke {value}%", "Langsung ubah volume audio utama Windows", "AUDIO", CommandKind.SetVolume, value.ToString(CultureInfo.InvariantCulture)));
			}
		}
		if (TryEvaluateMath(text, out string formatted))
		{
			list.Add(new CommandResult("= " + formatted, "Hasil dari " + text.TrimStart('=') + " · Enter untuk salin ke Clipboard", "HITUNG", CommandKind.CopyMath, formatted));
		}
		HashSet<string> hashSet = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
		(string, string, string, string, CommandKind, string)[] builtIns = BuiltIns;
		for (int num2 = 0; num2 < builtIns.Length; num2++)
		{
			(string, string, string, string, CommandKind, string) tuple = builtIns[num2];
			if ((tuple.Item1.Contains(text, StringComparison.OrdinalIgnoreCase) || tuple.Item2.Contains(text, StringComparison.OrdinalIgnoreCase)) && hashSet.Add(tuple.Item2))
			{
				list.Add(new CommandResult(tuple.Item2, tuple.Item3, tuple.Item4, tuple.Item5, tuple.Item6));
			}
			if (list.Count >= 4)
			{
				break;
			}
		}
		if (list.Count < 4)
		{
			foreach (DockAppItem app in apps)
			{
				string fileNameWithoutExtension = Path.GetFileNameWithoutExtension(app.ExePath);
				if (app.DisplayName.Contains(text, StringComparison.OrdinalIgnoreCase) || fileNameWithoutExtension.Contains(text, StringComparison.OrdinalIgnoreCase))
				{
					string text4 = (app.IsRunning ? ("Fokus: " + app.DisplayName) : ("Jalankan: " + app.DisplayName));
					if (hashSet.Add(text4))
					{
						list.Add(new CommandResult(text4, app.IsRunning ? "Jendela sedang aktif" : app.ExePath, app.IsRunning ? "AKTIF" : "APP", CommandKind.LaunchApp, app.ExePath));
					}
				}
				if (list.Count >= 4)
				{
					break;
				}
			}
		}
		if (list.Count < 4)
		{
			string text5;
			if (!text.StartsWith("? "))
			{
				text5 = text;
			}
			else
			{
				string text2 = text;
				text5 = text2.Substring(2, text2.Length - 2).Trim();
			}
			string text6 = text5;
			if (!string.IsNullOrWhiteSpace(text6))
			{
				list.Add(new CommandResult("Cari \"" + text6 + "\" di Browser", "Buka pencarian cepat di browser default", "WEB", CommandKind.WebSearch, text6));
			}
		}
		return list.Take(4).ToList();
	}
}
