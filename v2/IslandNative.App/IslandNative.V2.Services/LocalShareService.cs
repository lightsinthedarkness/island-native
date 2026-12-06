using System;
using System.IO;
using System.Net;
using System.Net.NetworkInformation;
using System.Net.Sockets;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using IslandNative.V2.Core;

namespace IslandNative.V2.Services;

public sealed class LocalShareService : IDisposable
{
	private TcpListener? _listener;

	private CancellationTokenSource? _cts;

	private bool _disposed;

	public LocalShareSession? CurrentSession { get; private set; }

	public event Action? Changed;

	public LocalShareSession? StartSharing(string filePath, bool forceLoopbackForTest = false)
	{
		StopSharing(notify: false);
		if (string.IsNullOrWhiteSpace(filePath) || !File.Exists(filePath))
		{
			return null;
		}
		try
		{
			string value = (forceLoopbackForTest ? "127.0.0.1" : GetBestLanIPv4());
			IPAddress localaddr = (forceLoopbackForTest ? IPAddress.Loopback : IPAddress.Any);
			_listener = new TcpListener(localaddr, 0);
			_listener.Start();
			int port = ((IPEndPoint)_listener.LocalEndpoint).Port;
			string token = Guid.NewGuid().ToString("N").Substring(0, 10);
			string fileName = Path.GetFileName(filePath);
			string value2 = Uri.EscapeDataString(fileName);
			string text = $"http://{value}:{port}/f/{token}/{value2}";
			byte[] qrPngBytes = QrCode.RenderPng(text, 5) ?? Array.Empty<byte>();
			LocalShareSession result = (CurrentSession = new LocalShareSession(filePath, fileName, text, qrPngBytes));
			_cts = new CancellationTokenSource();
			CancellationToken ct = _cts.Token;
			TcpListener listenerRef = _listener;
			Task.Run(() => AcceptLoopAsync(listenerRef, filePath, fileName, token, ct), ct);
			this.Changed?.Invoke();
			return result;
		}
		catch
		{
			StopSharing(notify: false);
			return null;
		}
	}

	private static async Task AcceptLoopAsync(TcpListener listener, string filePath, string fileName, string token, CancellationToken ct)
	{
		while (!ct.IsCancellationRequested)
		{
			TcpClient client = null;
			try
			{
				client = await listener.AcceptTcpClientAsync(ct);
				Task.Run(() => HandleClientAsync(client, filePath, fileName, token), ct);
			}
			catch
			{
				client?.Dispose();
				break;
			}
		}
	}

	private static async Task HandleClientAsync(TcpClient client, string filePath, string fileName, string token)
	{
		using (client)
		{
			_ = 6;
			try
			{
				using NetworkStream stream = client.GetStream();
				using StreamReader reader = new StreamReader(stream, Encoding.ASCII, detectEncodingFromByteOrderMarks: true, -1, leaveOpen: true);
				string reqLine = await reader.ReadLineAsync();
				if (string.IsNullOrEmpty(reqLine))
				{
					return;
				}
				while (!string.IsNullOrEmpty(await reader.ReadLineAsync()))
				{
				}
				if (!reqLine.Contains("/f/" + token + "/", StringComparison.OrdinalIgnoreCase) || !File.Exists(filePath))
				{
					byte[] bytes = Encoding.ASCII.GetBytes("HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found");
					await stream.WriteAsync(bytes);
					return;
				}
				FileInfo fileInfo = new FileInfo(filePath);
				string text = fileName.Replace("\"", "");
				string s = "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\n" + $"Content-Length: {fileInfo.Length}\r\n" + "Content-Disposition: attachment; filename=\"" + text + "\"\r\nConnection: close\r\n\r\n";
				byte[] bytes2 = Encoding.UTF8.GetBytes(s);
				await stream.WriteAsync(bytes2);
				await using FileStream fs = new FileStream(filePath, FileMode.Open, FileAccess.Read, FileShare.ReadWrite);
				await fs.CopyToAsync(stream);
				await stream.FlushAsync();
			}
			catch
			{
			}
		}
	}

	public static string GetBestLanIPv4()
	{
		try
		{
			NetworkInterface[] allNetworkInterfaces = NetworkInterface.GetAllNetworkInterfaces();
			foreach (NetworkInterface networkInterface in allNetworkInterfaces)
			{
				if (networkInterface.OperationalStatus != OperationalStatus.Up)
				{
					continue;
				}
				NetworkInterfaceType networkInterfaceType = networkInterface.NetworkInterfaceType;
				if ((networkInterfaceType == NetworkInterfaceType.Loopback || networkInterfaceType == NetworkInterfaceType.Tunnel) ? true : false)
				{
					continue;
				}
				foreach (UnicastIPAddressInformation unicastAddress in networkInterface.GetIPProperties().UnicastAddresses)
				{
					if (unicastAddress.Address.AddressFamily == AddressFamily.InterNetwork && !IPAddress.IsLoopback(unicastAddress.Address))
					{
						string text = unicastAddress.Address.ToString();
						if (text.StartsWith("192.168.") || text.StartsWith("10.") || text.StartsWith("172."))
						{
							return text;
						}
					}
				}
			}
		}
		catch
		{
		}
		return "127.0.0.1";
	}

	public void StopSharing()
	{
		StopSharing(notify: true);
	}

	private void StopSharing(bool notify)
	{
		try
		{
			_cts?.Cancel();
		}
		catch
		{
		}
		try
		{
			_listener?.Stop();
		}
		catch
		{
		}
		try
		{
			_cts?.Dispose();
		}
		catch
		{
		}
		_cts = null;
		_listener = null;
		bool flag = CurrentSession != null;
		CurrentSession = null;
		if (notify && flag && !_disposed)
		{
			this.Changed?.Invoke();
		}
	}

	public void Dispose()
	{
		_disposed = true;
		StopSharing(notify: false);
	}
}
