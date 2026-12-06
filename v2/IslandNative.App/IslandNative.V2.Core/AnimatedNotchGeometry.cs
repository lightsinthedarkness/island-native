using System;

namespace IslandNative.V2.Core;

public sealed class AnimatedNotchGeometry
{
	private float _startW = 240f;

	private float _startH = 36f;

	private float _startR = 16f;

	private float _targetW = 240f;

	private float _targetH = 36f;

	private float _targetR = 16f;

	private float _elapsed;

	private NotchSpring _springKind;

	private bool _settled = true;

	public float Width { get; private set; } = 240f;

	public float Height { get; private set; } = 36f;

	public float Radius { get; private set; } = 16f;

	public bool IsAnimating => !_settled;

	public void SetTarget(float w, float h, float r, NotchSpring kind, bool immediate = false)
	{
		if (immediate)
		{
			Width = (_startW = (_targetW = w));
			Height = (_startH = (_targetH = h));
			Radius = (_startR = (_targetR = r));
			_settled = true;
		}
		else if (!(MathF.Abs(_targetW - w) < 0.5f) || !(MathF.Abs(_targetH - h) < 0.5f) || !(MathF.Abs(_targetR - r) < 0.5f))
		{
			_startW = Width;
			_startH = Height;
			_startR = Radius;
			_targetW = w;
			_targetH = h;
			_targetR = r;
			_springKind = kind;
			_elapsed = 0f;
			_settled = false;
		}
	}

	public bool Step(float dtSeconds, float speedMultiplier = 1f)
	{
		if (_settled)
		{
			return false;
		}
		_elapsed += MathF.Max(dtSeconds, 0.001f) * MathF.Max(speedMultiplier, 0.25f);
		float velocity;
		float num = SpringPhysics.Displacement(SpringPhysics.ForShape(_springKind), _elapsed, out velocity);
		float velocity2;
		float num2 = SpringPhysics.Displacement(SpringPhysics.ForHeight(_springKind), _elapsed, out velocity2);
		Width = MathF.Max(48f, _targetW + (_startW - _targetW) * num);
		Height = MathF.Max(8f, _targetH + (_startH - _targetH) * num2);
		Radius = MathF.Max(4f, MathF.Min(Height / 2f, _targetR + (_startR - _targetR) * num));
		if (_elapsed > 1.35f || (MathF.Abs(Width - _targetW) < 0.35f && MathF.Abs(Height - _targetH) < 0.35f && MathF.Abs(velocity) < 0.02f && MathF.Abs(velocity2) < 0.02f))
		{
			Width = _targetW;
			Height = _targetH;
			Radius = _targetR;
			_settled = true;
		}
		return true;
	}
}
