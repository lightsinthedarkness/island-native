using System;
using System.Threading.Tasks;

namespace IslandNative.V2.Services;

public sealed class AgentApprovalRequest
{
	private readonly TaskCompletionSource<AgentDecision> _tcs = new TaskCompletionSource<AgentDecision>(TaskCreationOptions.RunContinuationsAsynchronously);

	public string Id { get; init; } = Guid.NewGuid().ToString("N");

	public string AgentName { get; init; } = "Claude Code";

	public string ToolName { get; init; } = "Bash";

	public string CommandPreview { get; init; } = "";

	public string WorkingDirectory { get; init; } = "";

	public DateTime CreatedAt { get; init; } = DateTime.UtcNow;

	public int TimeoutSeconds { get; init; } = 108;

	public Task<AgentDecision> DecisionTask => _tcs.Task;

	public void Resolve(AgentDecision decision)
	{
		_tcs.TrySetResult(decision);
	}
}
