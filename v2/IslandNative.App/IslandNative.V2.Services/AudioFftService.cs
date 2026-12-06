using System;
using FftSharp;
using FftSharp.Windows;
using NAudio.Wave;

namespace IslandNative.V2.Services;

public sealed class AudioFftService : IDisposable
{
	public const int BandCount = 12;

	private const int FftSize = 1024;

	private WasapiLoopbackCapture? _capture;

	private readonly double[] _sampleRing = new double[1024];

	private int _ringPos;

	private readonly float[] _smoothed = new float[12];

	private readonly object _lock = new object();

	private bool _running;

	public bool IsRunning => _running;

	public void Start()
	{
		if (_running)
		{
			return;
		}
		try
		{
			_capture = new WasapiLoopbackCapture();
			_capture.DataAvailable += OnAudioData;
			_capture.StartRecording();
			_running = true;
		}
		catch
		{
			_running = false;
		}
	}

	public void Stop()
	{
		_running = false;
		try
		{
			if (_capture != null)
			{
				_capture.DataAvailable -= OnAudioData;
				_capture.StopRecording();
				_capture.Dispose();
				_capture = null;
			}
		}
		catch
		{
		}
	}

	public float[] GetBands()
	{
		float[] array = new float[12];
		lock (_lock)
		{
			for (int i = 0; i < 12; i++)
			{
				_smoothed[i] *= 0.9f;
				array[i] = _smoothed[i];
			}
			return array;
		}
	}

	private void OnAudioData(object? sender, WaveInEventArgs e)
	{
		if (e.BytesRecorded < 4 || _capture == null)
		{
			return;
		}
		int num = _capture.WaveFormat.BitsPerSample / 8;
		int num2 = Math.Max(1, _capture.WaveFormat.Channels);
		int num3 = num * num2;
		if (num3 <= 0)
		{
			return;
		}
		bool flag = false;
		for (int i = 0; i + num3 <= e.BytesRecorded; i += num3)
		{
			float num4 = ((num == 4) ? BitConverter.ToSingle(e.Buffer, i) : ((float)BitConverter.ToInt16(e.Buffer, i) / 32768f));
			_sampleRing[_ringPos++] = num4;
			if (_ringPos >= 1024)
			{
				_ringPos = 0;
				flag = true;
			}
		}
		if (!flag)
		{
			return;
		}
		float[] array = ComputeBands(_sampleRing);
		lock (_lock)
		{
			for (int j = 0; j < 12; j++)
			{
				_smoothed[j] = ((array[j] > _smoothed[j]) ? (_smoothed[j] * 0.35f + array[j] * 0.65f) : (_smoothed[j] * 0.8f + array[j] * 0.2f));
			}
		}
	}

	public static float[] ComputeBands(double[] samples, int bandCount = 12)
	{
		float[] array = new float[bandCount];
		if (samples.Length < 64 || bandCount <= 0)
		{
			return array;
		}
		double[] array2 = new double[samples.Length];
		Array.Copy(samples, array2, samples.Length);
		new Hanning().ApplyInPlace(array2);
		double[] array3 = FFT.Magnitude(FFT.Forward(array2));
		int num = Math.Min(array3.Length / 2, 180);
		if (num <= bandCount)
		{
			return array;
		}
		for (int i = 0; i < bandCount; i++)
		{
			double y = (double)i / (double)bandCount;
			double y2 = (double)(i + 1) / (double)bandCount;
			int num2 = Math.Max(1, (int)Math.Pow(num, y));
			int num3 = Math.Clamp((int)Math.Pow(num, y2), num2 + 1, num);
			double num4 = 0.0;
			for (int j = num2; j < num3; j++)
			{
				num4 += array3[j];
			}
			double num5 = num4 / (double)(num3 - num2);
			float num6 = (float)Math.Clamp(Math.Log10(1.0 + num5 * 180.0) / 1.45, 0.0, 1.0);
			array[i] = num6;
		}
		return array;
	}

	public void Dispose()
	{
		Stop();
	}
}
