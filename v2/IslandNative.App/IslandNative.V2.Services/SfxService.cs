using System;
using System.IO;
using System.Linq;
using System.Media;
using System.Text;
using System.Threading.Tasks;

namespace IslandNative.V2.Services;

public static class SfxService
{
	public static void PlayClick()
	{
		PlayToneAsync(660.0, 42, 0.14);
	}

	public static void PlayAlertChime()
	{
		PlayDualToneAsync(587.33, 880.0, 75, 0.18);
	}

	private static void PlayToneAsync(double freq, int durationMs, double gain)
	{
		Task.Run(delegate
		{
			try
			{
				using MemoryStream stream = BuildWav(new(double, int)[1] { (freq, durationMs) }, gain);
				using SoundPlayer soundPlayer = new SoundPlayer(stream);
				soundPlayer.PlaySync();
			}
			catch
			{
			}
		});
	}

	private static void PlayDualToneAsync(double f1, double f2, int eachMs, double gain)
	{
		Task.Run(delegate
		{
			try
			{
				using MemoryStream stream = BuildWav(new(double, int)[2]
				{
					(f1, eachMs),
					(f2, eachMs + 30)
				}, gain);
				using SoundPlayer soundPlayer = new SoundPlayer(stream);
				soundPlayer.PlaySync();
			}
			catch
			{
			}
		});
	}

	public static MemoryStream BuildWav((double freq, int ms)[] notes, double gain)
	{
		int num = notes.Sum(((double freq, int ms) n) => 22050 * n.ms / 1000) * 2;
		MemoryStream memoryStream = new MemoryStream(44 + num);
		using BinaryWriter binaryWriter = new BinaryWriter(memoryStream, Encoding.ASCII, leaveOpen: true);
		binaryWriter.Write("RIFF".ToCharArray());
		binaryWriter.Write(36 + num);
		binaryWriter.Write("WAVEfmt ".ToCharArray());
		binaryWriter.Write(16);
		binaryWriter.Write((short)1);
		binaryWriter.Write((short)1);
		binaryWriter.Write(22050);
		binaryWriter.Write(44100);
		binaryWriter.Write((short)2);
		binaryWriter.Write((short)16);
		binaryWriter.Write("data".ToCharArray());
		binaryWriter.Write(num);
		for (int num2 = 0; num2 < notes.Length; num2++)
		{
			(double freq, int ms) tuple = notes[num2];
			double item = tuple.freq;
			int item2 = tuple.ms;
			int num3 = 22050 * item2 / 1000;
			for (int num4 = 0; num4 < num3; num4++)
			{
				double num5 = Math.Sin(Math.PI * (double)num4 / (double)num3);
				double num6 = Math.Sin(Math.PI * 2.0 * item * (double)num4 / 22050.0) * num5 * gain;
				binaryWriter.Write((short)(num6 * 32767.0));
			}
		}
		memoryStream.Position = 0L;
		return memoryStream;
	}
}
