using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Pipes;
using System.Security.AccessControl;
using System.Security.Principal;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;

namespace IslandNative.V2.Services;

public sealed class AgentPipeService : IDisposable
{
	private Thread? _thread;

	private volatile bool _stop;

	private readonly HashSet<string> _alwaysAllowedTools = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

	public string PipeName { get; }

	public string Status { get; private set; } = "nonaktif";

	public AgentActivityState CurrentActivity { get; private set; } = new AgentActivityState(IsActive: false, "", "", DateTime.MinValue);

	public event Action<AgentActivityState>? ActivityChanged;

	public event Action<AgentApprovalRequest>? ApprovalRequested;

	public AgentPipeService(string? customPipeName = null)
	{
		if (!string.IsNullOrEmpty(customPipeName))
		{
			PipeName = customPipeName;
			return;
		}
		string text;
		try
		{
			text = WindowsIdentity.GetCurrent().User?.Value ?? Environment.UserName;
		}
		catch
		{
			text = Environment.UserName;
		}
		PipeName = "IslandNative-" + text;
	}

	public void Start()
	{
		if (_thread == null || !_thread.IsAlive)
		{
			_stop = false;
			_thread = new Thread(ListenLoop)
			{
				IsBackground = true,
				Name = "IslandNative.V2.AgentPipe"
			};
			_thread.Start();
		}
	}

	public void SimulateApprovalRequest()
	{
		AgentApprovalRequest obj = new AgentApprovalRequest
		{
			AgentName = "Claude Code",
			ToolName = "Bash",
			CommandPreview = "dotnet build IslandNative.v2.sln -c Release",
			WorkingDirectory = "...\\islandnatif\\v2"
		};
		this.ApprovalRequested?.Invoke(obj);
	}

	private void ListenLoop()
	{
		Status = "aktif";
		while (!_stop)
		{
			NamedPipeServerStream namedPipeServerStream = null;
			try
			{
				namedPipeServerStream = CreatePipeServer();
				namedPipeServerStream.WaitForConnection();
				NamedPipeServerStream connected = namedPipeServerStream;
				namedPipeServerStream = null;
				Task.Run(() => HandleClientAsync(connected));
			}
			catch
			{
				if (_stop)
				{
					break;
				}
				try
				{
					namedPipeServerStream?.Dispose();
				}
				catch
				{
				}
				Thread.Sleep(500);
			}
		}
		Status = "nonaktif";
	}

	private NamedPipeServerStream CreatePipeServer()
	{
		try
		{
			PipeSecurity pipeSecurity = new PipeSecurity();
			SecurityIdentifier user = WindowsIdentity.GetCurrent().User;
			if (user != null)
			{
				pipeSecurity.SetAccessRuleProtection(isProtected: true, preserveInheritance: false);
				pipeSecurity.AddAccessRule(new PipeAccessRule(user, PipeAccessRights.FullControl, AccessControlType.Allow));
				return NamedPipeServerStreamAcl.Create(PipeName, PipeDirection.InOut, 8, PipeTransmissionMode.Byte, PipeOptions.Asynchronous, 65536, 65536, pipeSecurity);
			}
		}
		catch
		{
		}
		return new NamedPipeServerStream(PipeName, PipeDirection.InOut, 8, PipeTransmissionMode.Byte, PipeOptions.Asynchronous);
	}

	private async Task HandleClientAsync(NamedPipeServerStream pipe)
	{
		using (pipe)
		{
			_ = 4;
			try
			{
				using StreamReader reader = new StreamReader(pipe, Encoding.UTF8, detectEncodingFromByteOrderMarks: true, -1, leaveOpen: true);
				string text = await reader.ReadLineAsync();
				if (string.IsNullOrWhiteSpace(text))
				{
					return;
				}
				var (text2, toolName, commandPreview, workingDirectory) = ParseHookPayload(text);
				if (text2.Equals("PermissionRequest", StringComparison.OrdinalIgnoreCase))
				{
					AgentDecision agentDecision;
					if (_alwaysAllowedTools.Contains(toolName))
					{
						agentDecision = AgentDecision.AllowAlwaysSession;
					}
					else
					{
						AgentApprovalRequest req = new AgentApprovalRequest
						{
							AgentName = "Claude Code",
							ToolName = toolName,
							CommandPreview = commandPreview,
							WorkingDirectory = workingDirectory
						};
						this.ApprovalRequested?.Invoke(req);
						AgentDecision agentDecision2 = ((await Task.WhenAny(req.DecisionTask, Task.Delay(TimeSpan.FromSeconds(req.TimeoutSeconds))) == req.DecisionTask) ? (await req.DecisionTask) : AgentDecision.Deny);
						agentDecision = agentDecision2;
						if (agentDecision == AgentDecision.AllowAlwaysSession)
						{
							_alwaysAllowedTools.Add(toolName);
						}
					}
					string text3 = JsonSerializer.Serialize(new
					{
						decision = ((agentDecision == AgentDecision.Deny) ? "deny" : "allow"),
						always = (agentDecision == AgentDecision.AllowAlwaysSession)
					});
					byte[] bytes = Encoding.UTF8.GetBytes(text3 + "\n");
					await pipe.WriteAsync(bytes);
					await pipe.FlushAsync();
				}
				else if (text2.Equals("Stop", StringComparison.OrdinalIgnoreCase) || text2.Equals("SessionEnd", StringComparison.OrdinalIgnoreCase))
				{
					CurrentActivity = new AgentActivityState(IsActive: false, "", "", DateTime.MinValue);
					this.ActivityChanged?.Invoke(CurrentActivity);
				}
				else
				{
					CurrentActivity = new AgentActivityState(IsActive: true, "Claude Code", string.IsNullOrEmpty(toolName) ? text2 : (toolName ?? ""), DateTime.UtcNow);
					this.ActivityChanged?.Invoke(CurrentActivity);
				}
			}
			catch
			{
			}
		}
	}

	public static (string EventName, string ToolName, string CommandPreview, string Cwd) ParseHookPayload(string json)
	{
		try
		{
			using JsonDocument jsonDocument = JsonDocument.Parse(json);
			JsonElement rootElement = jsonDocument.RootElement;
			JsonElement value;
			string item = (rootElement.TryGetProperty("hook_event_name", out value) ? (value.GetString() ?? "") : "");
			JsonElement value2;
			string item2 = (rootElement.TryGetProperty("tool_name", out value2) ? (value2.GetString() ?? "Tool") : "Tool");
			JsonElement value3;
			string item3 = (rootElement.TryGetProperty("cwd", out value3) ? (value3.GetString() ?? "") : "");
			string item4 = "";
			if (rootElement.TryGetProperty("tool_input", out var value4))
			{
				item4 = ((value4.ValueKind != JsonValueKind.Object || !value4.TryGetProperty("command", out var value5)) ? value4.ToString() : (value5.GetString() ?? ""));
			}
			return (EventName: item, ToolName: item2, CommandPreview: item4, Cwd: item3);
		}
		catch
		{
			return (EventName: "", ToolName: "Tool", CommandPreview: "", Cwd: "");
		}
	}

	public void Dispose()
	{
		_stop = true;
	}
}
