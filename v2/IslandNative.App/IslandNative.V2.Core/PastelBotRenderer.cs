using System;
using SkiaSharp;

namespace IslandNative.V2.Core;

public static class PastelBotRenderer
{
	private readonly record struct BotColors(SKColor BodyLight, SKColor BodyBase, SKColor BodyShadow, SKColor Blush);

	public static BotMascotStyle ResolveCharacter(BotMascotStyle configured, bool isMusicPlaying, bool isAgentActive, bool isFocusRunning, float timeSec)
	{
		if (configured != BotMascotStyle.AutoSquad)
		{
			return configured;
		}
		if (isAgentActive)
		{
			return BotMascotStyle.PeachWizard;
		}
		if (isMusicPlaying)
		{
			return BotMascotStyle.LavenderMusic;
		}
		if (isFocusRunning)
		{
			return BotMascotStyle.ButterGoggles;
		}
		BotMascotStyle[] array = new BotMascotStyle[6]
		{
			BotMascotStyle.LavenderMusic,
			BotMascotStyle.PeachWizard,
			BotMascotStyle.MintExplorer,
			BotMascotStyle.SkyStarGlasses,
			BotMascotStyle.ButterGoggles,
			BotMascotStyle.LilacBeanie
		};
		int num = Math.Abs((int)(timeSec / 24f)) % array.Length;
		return array[num];
	}

	public static BotExpression ComputeExpression(BotRenderState state)
	{
		if (state.IsCelebrating)
		{
			return BotExpression.Celebrating;
		}
		if (state.IsSleeping)
		{
			return BotExpression.Sleepy;
		}
		if (state.IsHappy)
		{
			BotMascotStyle resolvedCharacter = state.ResolvedCharacter;
			if ((uint)(resolvedCharacter - 3) > 1u)
			{
				return BotExpression.Happy;
			}
			return BotExpression.Wink;
		}
		if (state.ResolvedCharacter == BotMascotStyle.LilacBeanie && MathF.Sin(state.TimeSec * 1.1f) > 0.2f)
		{
			return BotExpression.Happy;
		}
		if (state.ResolvedCharacter == BotMascotStyle.PeachWizard && state.TimeSec % 4.5f > 3.2f)
		{
			return BotExpression.Wink;
		}
		float num = state.TimeSec % 3.4f;
		if (num > 3.15f && num < 3.31f)
		{
			return BotExpression.Blink;
		}
		return BotExpression.Normal;
	}

	public static void Draw(SKCanvas canvas, float cx, float cy, float scale, BotRenderState state)
	{
		BotMascotStyle botMascotStyle = ((state.ResolvedCharacter == BotMascotStyle.AutoSquad) ? BotMascotStyle.LavenderMusic : state.ResolvedCharacter);
		BotColors palette = GetPalette(botMascotStyle);
		BotExpression botExpression = ComputeExpression(state);
		float num = ((state.IsMusicPlaying && !state.IsSleeping) ? Math.Clamp(state.AudioEnergy, 0f, 1f) : 0f);
		float num2 = (state.IsSleeping ? MathF.Sin(state.TimeSec * 1.3f) : MathF.Sin(state.TimeSec * 3f));
		float num3 = (state.IsCelebrating ? (MathF.Abs(MathF.Sin(state.TimeSec * 12f)) * 3.2f) : (state.IsHappy ? (MathF.Abs(MathF.Sin(state.TimeSec * 9.5f)) * 2.2f) : 0f));
		float num4 = (state.IsSleeping ? (0.8f - num2 * 0.45f) : ((0f - num2) * 0.85f - num * 2f - num3));
		float num5 = (state.IsSleeping ? (0.94f + num2 * 0.025f) : (1f + num2 * 0.032f + num * 0.08f + ((state.IsHappy || state.IsCelebrating) ? 0.06f : 0f)));
		float num6 = 1f / MathF.Sqrt(num5);
		float degrees = (state.IsSleeping ? (6.5f + MathF.Sin(state.TimeSec * 1.2f) * 2f) : (state.LookX * 4.5f + MathF.Sin(state.TimeSec * 2.1f) * 2.2f));
		canvas.Save();
		canvas.Translate(cx, cy + num4 * scale);
		canvas.Scale(scale * num6, scale * num5);
		canvas.RotateDegrees(degrees);
		using (SKPaint paint = new SKPaint
		{
			Color = new SKColor(0, 0, 0, 52),
			IsAntialias = true
		})
		{
			canvas.DrawOval(0f, 10.6f, 8.6f, 2.2f, paint);
		}
		float angleDeg = (state.IsSleeping ? (18f + MathF.Sin(state.TimeSec * 1.3f) * 4f) : ((0f - state.LookX) * 8f + MathF.Sin(state.TimeSec * 3.6f) * 6.5f));
		DrawPearlAntenna(canvas, botMascotStyle, angleDeg);
		if (botMascotStyle == BotMascotStyle.LavenderMusic)
		{
			DrawHeadphonesBand(canvas);
		}
		DrawHands(canvas, palette, state);
		DrawClayBody(canvas, botMascotStyle, palette);
		switch (botMascotStyle)
		{
		case BotMascotStyle.LavenderMusic:
			DrawHeadphonesCups(canvas);
			break;
		case BotMascotStyle.MintExplorer:
			DrawBucketHat(canvas);
			break;
		case BotMascotStyle.PeachWizard:
			DrawWizardHat(canvas);
			break;
		case BotMascotStyle.ButterGoggles:
			DrawAviatorGoggles(canvas);
			break;
		case BotMascotStyle.LilacBeanie:
			DrawRibbedBeanie(canvas);
			break;
		}
		DrawFace(canvas, palette, botExpression, state.IsSleeping ? 0f : state.LookX, state.IsSleeping ? 0.25f : state.LookY);
		if (botMascotStyle == BotMascotStyle.SkyStarGlasses)
		{
			DrawStarGlasses(canvas, state.IsSleeping ? 0f : state.LookX, state.IsSleeping ? 0.2f : state.LookY);
		}
		switch (botExpression)
		{
		case BotExpression.Sleepy:
			DrawSleepyZzz(canvas, state.TimeSec);
			break;
		case BotExpression.Celebrating:
			DrawCelebrationConfetti(canvas, state.TimeSec);
			break;
		}
		canvas.Restore();
	}

	private static BotColors GetPalette(BotMascotStyle ch)
	{
		return ch switch
		{
			BotMascotStyle.MintExplorer => new BotColors(new SKColor(225, 253, 246), new SKColor(172, 236, 224), new SKColor(122, 206, 194), new SKColor(251, 168, 190, 130)), 
			BotMascotStyle.PeachWizard => new BotColors(new SKColor(byte.MaxValue, 232, 236), new SKColor(253, 198, 208), new SKColor(235, 148, 168), new SKColor(244, 114, 152, 145)), 
			BotMascotStyle.SkyStarGlasses => new BotColors(new SKColor(219, 235, byte.MaxValue), new SKColor(168, 202, 254), new SKColor(118, 158, 242), new SKColor(244, 156, 198, 135)), 
			BotMascotStyle.ButterGoggles => new BotColors(new SKColor(byte.MaxValue, 249, 214), new SKColor(253, 231, 158), new SKColor(235, 194, 102), new SKColor(251, 146, 136, 135)), 
			BotMascotStyle.LilacBeanie => new BotColors(new SKColor(226, 214, byte.MaxValue), new SKColor(190, 170, 250), new SKColor(145, 120, 228), new SKColor(249, 158, 198, 140)), 
			_ => new BotColors(new SKColor(234, 224, byte.MaxValue), new SKColor(200, 182, 254), new SKColor(156, 134, 238), new SKColor(248, 162, 206, 140)), 
		};
	}

	private static void DrawPearlAntenna(SKCanvas canvas, BotMascotStyle ch, float angleDeg)
	{
		bool flag = ((ch == BotMascotStyle.PeachWizard || ch == BotMascotStyle.LilacBeanie) ? true : false);
		float dy = (flag ? (-8.5f) : (-7.5f));
		float num = ((ch == BotMascotStyle.PeachWizard) ? 7.2f : 6f);
		canvas.Save();
		canvas.Translate((ch == BotMascotStyle.PeachWizard) ? 2.5f : 0f, dy);
		canvas.RotateDegrees(angleDeg);
		using SKPaint paint = new SKPaint
		{
			Color = new SKColor(186, 168, 244),
			StrokeWidth = 2f,
			StrokeCap = SKStrokeCap.Round,
			IsAntialias = true
		};
		canvas.DrawLine(0f, 1.5f, 0f, 0f - num, paint);
		float num2 = 0f - num - 1.5f;
		float num3 = 3.2f;
		SKPaint sKPaint = new SKPaint();
		sKPaint.IsAntialias = true;
		sKPaint.Shader = SKShader.CreateRadialGradient(new SKPoint(-1.1f, num2 - 1.1f), num3 * 2.1f, new SKColor[4]
		{
			SKColors.White,
			new SKColor(232, 212, byte.MaxValue),
			new SKColor(168, 186, byte.MaxValue),
			new SKColor(216, 168, 245)
		}, new float[4] { 0f, 0.35f, 0.72f, 1f }, SKShaderTileMode.Clamp);
		using SKPaint paint2 = sKPaint;
		canvas.DrawCircle(0f, num2, num3, paint2);
		using SKPaint paint3 = new SKPaint
		{
			Color = new SKColor(byte.MaxValue, byte.MaxValue, byte.MaxValue, 230),
			IsAntialias = true
		};
		canvas.DrawCircle(-1f, num2 - 1f, 0.95f, paint3);
		canvas.Restore();
	}

	private static void DrawClayBody(SKCanvas canvas, BotMascotStyle ch, BotColors c)
	{
		SKRect rect = new SKRect(-9.2f, -8.8f, 9.2f, 9.8f);
		float rx = ((ch == BotMascotStyle.SkyStarGlasses) ? 8.8f : 9f);
		float ry = ((ch == BotMascotStyle.LavenderMusic) ? 9.4f : 8.6f);
		SKPaint sKPaint = new SKPaint();
		sKPaint.IsAntialias = true;
		sKPaint.Shader = SKShader.CreateRadialGradient(new SKPoint(-3.4f, -4.6f), 17.5f, new SKColor[3] { c.BodyLight, c.BodyBase, c.BodyShadow }, new float[3] { 0f, 0.56f, 1f }, SKShaderTileMode.Clamp);
		using SKPaint paint = sKPaint;
		canvas.DrawRoundRect(rect, rx, ry, paint);
		using SKPaint paint2 = new SKPaint
		{
			Color = new SKColor(byte.MaxValue, byte.MaxValue, byte.MaxValue, 115),
			IsAntialias = true
		};
		canvas.Save();
		canvas.Translate(-3.6f, -4.8f);
		canvas.RotateDegrees(-24f);
		canvas.DrawOval(0f, 0f, 2.7f, 1.3f, paint2);
		canvas.Restore();
		using SKPaint paint3 = new SKPaint
		{
			Color = new SKColor(byte.MaxValue, byte.MaxValue, byte.MaxValue, 70),
			Style = SKPaintStyle.Stroke,
			StrokeWidth = 0.7f,
			IsAntialias = true
		};
		canvas.DrawRoundRect(rect, rx, ry, paint3);
	}

	private static void DrawHands(SKCanvas canvas, BotColors c, BotRenderState state)
	{
		float num = ((state.IsWaving || state.IsHappy) ? (MathF.Sin(state.TimeSec * 14f) * 2.4f) : (MathF.Sin(state.TimeSec * 3f) * 0.5f));
		SKPaint sKPaint = new SKPaint();
		sKPaint.IsAntialias = true;
		sKPaint.Shader = SKShader.CreateRadialGradient(new SKPoint(-1f, -1f), 5f, new SKColor[2] { c.BodyLight, c.BodyShadow }, SKShaderTileMode.Clamp);
		using SKPaint paint = sKPaint;
		canvas.Save();
		canvas.Translate(-9.6f, 2.5f + num * 0.35f);
		canvas.DrawOval(0f, 0f, 2.6f, 2.2f, paint);
		canvas.Restore();
		canvas.Save();
		canvas.Translate(9.6f, ((state.IsHappy || state.IsWaving) ? (-0.6f) : 2.5f) - num);
		canvas.DrawOval(0f, 0f, 2.6f, 2.2f, paint);
		canvas.Restore();
	}

	private static void DrawFace(SKCanvas canvas, BotColors c, BotExpression expr, float lookX, float lookY)
	{
		float num = Math.Clamp(lookX, -1f, 1f) * 1.6f;
		float num2 = Math.Clamp(lookY, -1f, 1f) * 1.1f;
		using (SKPaint paint = new SKPaint
		{
			Color = c.Blush,
			IsAntialias = true
		})
		{
			canvas.DrawOval(-5.4f + num * 0.6f, 3f + num2 * 0.5f, 1.8f, 1.05f, paint);
			canvas.DrawOval(5.4f + num * 0.6f, 3f + num2 * 0.5f, 1.8f, 1.05f, paint);
		}
		SKColor color = new SKColor(22, 20, 36);
		using SKPaint paint2 = new SKPaint
		{
			Color = color,
			IsAntialias = true
		};
		using SKPaint paint3 = new SKPaint
		{
			Color = color,
			Style = SKPaintStyle.Stroke,
			StrokeWidth = 1.5f,
			StrokeCap = SKStrokeCap.Round,
			IsAntialias = true
		};
		using SKPaint paint4 = new SKPaint
		{
			Color = SKColors.White,
			IsAntialias = true
		};
		float num3 = -3.1f + num;
		float num4 = 3.1f + num;
		float num5 = 0.6f + num2;
		if ((expr == BotExpression.Happy || expr == BotExpression.Celebrating) ? true : false)
		{
			canvas.DrawArc(new SKRect(num3 - 2f, num5 - 1.5f, num3 + 2f, num5 + 2.3f), 200f, 140f, useCenter: false, paint3);
			canvas.DrawArc(new SKRect(num4 - 2f, num5 - 1.5f, num4 + 2f, num5 + 2.3f), 200f, 140f, useCenter: false, paint3);
		}
		else
		{
			switch (expr)
			{
			case BotExpression.Sleepy:
				canvas.DrawArc(new SKRect(num3 - 1.9f, num5 - 0.8f, num3 + 1.9f, num5 + 2f), 20f, 140f, useCenter: false, paint3);
				canvas.DrawArc(new SKRect(num4 - 1.9f, num5 - 0.8f, num4 + 1.9f, num5 + 2f), 20f, 140f, useCenter: false, paint3);
				break;
			case BotExpression.Blink:
				canvas.DrawLine(num3 - 1.7f, num5 + 0.4f, num3 + 1.7f, num5 + 0.4f, paint3);
				canvas.DrawLine(num4 - 1.7f, num5 + 0.4f, num4 + 1.7f, num5 + 0.4f, paint3);
				break;
			default:
				canvas.DrawOval(num3, num5, 1.55f, 2.35f, paint2);
				canvas.DrawCircle(num3 - 0.5f, num5 - 0.85f, 0.58f, paint4);
				if (expr == BotExpression.Wink)
				{
					canvas.DrawArc(new SKRect(num4 - 2f, num5 - 1.2f, num4 + 2f, num5 + 2.2f), 205f, 130f, useCenter: false, paint3);
					break;
				}
				canvas.DrawOval(num4, num5, 1.55f, 2.35f, paint2);
				canvas.DrawCircle(num4 - 0.5f, num5 - 0.85f, 0.58f, paint4);
				break;
			}
		}
		using SKPaint paint5 = new SKPaint
		{
			Color = color,
			Style = SKPaintStyle.Stroke,
			StrokeWidth = 1.25f,
			StrokeCap = SKStrokeCap.Round,
			IsAntialias = true
		};
		bool flag = ((expr == BotExpression.Happy || expr == BotExpression.Celebrating) ? true : false);
		float num6 = (flag ? 2.2f : ((expr == BotExpression.Sleepy) ? 1f : 1.5f));
		if (expr == BotExpression.Sleepy)
		{
			canvas.DrawCircle(num, 3.6f + num2, 0.85f, paint5);
		}
		else
		{
			canvas.DrawArc(new SKRect(num - num6, 2.1f + num2, num + num6, 4.7f + num2), 20f, 140f, useCenter: false, paint5);
		}
	}

	private static void DrawSleepyZzz(SKCanvas canvas, float timeSec)
	{
		float num = timeSec * 0.55f % 1f;
		float num2 = (timeSec * 0.55f + 0.5f) % 1f;
		DrawFloatingZ(canvas, 8.2f + num * 3.2f, -5.5f - num * 7f, 3.2f + num * 1.4f, (byte)(220f * (1f - num)));
		DrawFloatingZ(canvas, 9.8f + num2 * 3.5f, -7.2f - num2 * 7.5f, 3.8f + num2 * 1.8f, (byte)(220f * (1f - num2)));
	}

	private static void DrawFloatingZ(SKCanvas canvas, float x, float y, float sz, byte alpha)
	{
		if (alpha < 15)
		{
			return;
		}
		using SKPaint paint = new SKPaint
		{
			Color = new SKColor(196, 181, 253, alpha),
			Style = SKPaintStyle.Stroke,
			StrokeWidth = 1.05f,
			StrokeCap = SKStrokeCap.Round,
			StrokeJoin = SKStrokeJoin.Round,
			IsAntialias = true
		};
		float num = sz * 0.55f;
		using SKPath sKPath = new SKPath();
		sKPath.MoveTo(x - num, y - num);
		sKPath.LineTo(x + num, y - num);
		sKPath.LineTo(x - num, y + num);
		sKPath.LineTo(x + num, y + num);
		canvas.DrawPath(sKPath, paint);
	}

	private static void DrawCelebrationConfetti(SKCanvas canvas, float timeSec)
	{
		SKColor[] array = new SKColor[4]
		{
			new SKColor(250, 204, 21),
			new SKColor(52, 211, 153),
			new SKColor(244, 114, 182),
			new SKColor(96, 165, 250)
		};
		for (int i = 0; i < 6; i++)
		{
			float num = (timeSec * 1.6f + (float)i * 0.17f) % 1f;
			float x = (float)Math.PI * -17f / 20f + (float)i * 0.43982297f;
			float num2 = 9.5f + num * 6.5f;
			float cx = MathF.Cos(x) * num2;
			float cy = -3f + MathF.Sin(x) * num2;
			byte alpha = (byte)(240f * (1f - num * 0.75f));
			using SKPaint paint = new SKPaint
			{
				Color = array[i % array.Length].WithAlpha(alpha),
				IsAntialias = true
			};
			if (i % 2 == 0)
			{
				DrawTinyStar(canvas, cx, cy, 1.9f, paint);
			}
			else
			{
				canvas.DrawCircle(cx, cy, 1.15f, paint);
			}
		}
	}

	private static void DrawHeadphonesBand(SKCanvas canvas)
	{
		using SKPaint paint = new SKPaint
		{
			Color = new SKColor(248, 245, 240),
			Style = SKPaintStyle.Stroke,
			StrokeWidth = 2.4f,
			StrokeCap = SKStrokeCap.Round,
			IsAntialias = true
		};
		canvas.DrawArc(new SKRect(-10.5f, -10.3f, 10.5f, 8f), 192f, 156f, useCenter: false, paint);
	}

	private static void DrawHeadphonesCups(SKCanvas canvas)
	{
		using SKPaint paint = new SKPaint
		{
			Color = new SKColor(250, 247, 242),
			IsAntialias = true
		};
		using SKPaint paint2 = new SKPaint
		{
			Color = new SKColor(214, 206, 224),
			IsAntialias = true
		};
		canvas.DrawRoundRect(new SKRect(-11.4f, -4.2f, -7.8f, 2.2f), 1.8f, 1.8f, paint);
		canvas.DrawRoundRect(new SKRect(-10.7f, -3.2f, -8.5f, 1.2f), 1.1f, 1.1f, paint2);
		canvas.DrawRoundRect(new SKRect(7.8f, -4.2f, 11.4f, 2.2f), 1.8f, 1.8f, paint);
		canvas.DrawRoundRect(new SKRect(8.5f, -3.2f, 10.7f, 1.2f), 1.1f, 1.1f, paint2);
	}

	private static void DrawBucketHat(SKCanvas canvas)
	{
		using SKPaint paint = new SKPaint
		{
			Color = new SKColor(246, 238, 224),
			IsAntialias = true
		};
		using SKPaint paint2 = new SKPaint
		{
			Color = new SKColor(238, 228, 210),
			IsAntialias = true
		};
		using SKPaint paint3 = new SKPaint
		{
			Color = new SKColor(198, 184, 162),
			Style = SKPaintStyle.Stroke,
			StrokeWidth = 0.8f,
			IsAntialias = true
		};
		canvas.DrawRoundRect(new SKRect(-8.2f, -10.8f, 8.2f, -4.2f), 4.2f, 3.6f, paint2);
		canvas.DrawOval(0f, -4.8f, 10.6f, 2.7f, paint);
		canvas.DrawArc(new SKRect(-9.8f, -6.5f, 9.8f, -3f), 15f, 150f, useCenter: false, paint3);
	}

	private static void DrawWizardHat(SKCanvas canvas)
	{
		using SKPaint paint = new SKPaint
		{
			Color = new SKColor(252, 244, 232),
			IsAntialias = true
		};
		using SKPaint paint2 = new SKPaint
		{
			Color = new SKColor(240, 228, 212),
			IsAntialias = true
		};
		using SKPaint paint3 = new SKPaint
		{
			Color = new SKColor(245, 186, 65),
			IsAntialias = true
		};
		using SKPath sKPath = new SKPath();
		sKPath.MoveTo(-9.2f, -5.2f);
		sKPath.QuadTo(-5.5f, -14.2f, -9.8f, -13.2f);
		sKPath.QuadTo(-1f, -13.8f, 4.2f, -6.4f);
		sKPath.Close();
		canvas.DrawPath(sKPath, paint);
		canvas.Save();
		canvas.Translate(-2.2f, -5.8f);
		canvas.RotateDegrees(-14f);
		canvas.DrawRoundRect(new SKRect(-7.6f, -1.6f, 7.6f, 1.4f), 1.4f, 1.4f, paint2);
		canvas.Restore();
		DrawTinyStar(canvas, -3.2f, -8.8f, 2.1f, paint3);
	}

	private static void DrawAviatorGoggles(SKCanvas canvas)
	{
		using SKPaint paint = new SKPaint
		{
			Color = new SKColor(235, 224, 206),
			Style = SKPaintStyle.Stroke,
			StrokeWidth = 2f,
			IsAntialias = true
		};
		using SKPaint paint2 = new SKPaint
		{
			Color = new SKColor(252, 248, 242),
			IsAntialias = true
		};
		using SKPaint paint3 = new SKPaint
		{
			Color = new SKColor(156, 198, 245),
			IsAntialias = true
		};
		canvas.DrawLine(-8.8f, -5f, 8.8f, -5f, paint);
		canvas.DrawRoundRect(new SKRect(-7.6f, -7.8f, -0.8f, -3f), 2.2f, 2.2f, paint2);
		canvas.DrawRoundRect(new SKRect(0.8f, -7.8f, 7.6f, -3f), 2.2f, 2.2f, paint2);
		canvas.DrawRoundRect(new SKRect(-6.5f, -6.9f, -1.9f, -3.9f), 1.5f, 1.5f, paint3);
		canvas.DrawRoundRect(new SKRect(1.9f, -6.9f, 6.5f, -3.9f), 1.5f, 1.5f, paint3);
	}

	private static void DrawRibbedBeanie(SKCanvas canvas)
	{
		using SKPaint paint = new SKPaint
		{
			Color = new SKColor(196, 178, 252),
			IsAntialias = true
		};
		using SKPaint paint2 = new SKPaint
		{
			Color = new SKColor(212, 196, byte.MaxValue),
			IsAntialias = true
		};
		using SKPaint paint3 = new SKPaint
		{
			Color = new SKColor(156, 134, 232, 130),
			StrokeWidth = 0.8f,
			IsAntialias = true
		};
		canvas.DrawArc(new SKRect(-9.6f, -11.2f, 9.6f, 2.2f), 180f, 180f, useCenter: true, paint);
		canvas.DrawRoundRect(new SKRect(-10f, -5.6f, 10f, -1.6f), 2f, 2f, paint2);
		for (float num = -7.5f; num <= 7.5f; num += 2.5f)
		{
			canvas.DrawLine(num, -5.3f, num, -1.9f, paint3);
		}
		using SKPaint paint4 = new SKPaint
		{
			Color = SKColors.White,
			IsAntialias = true
		};
		using SKPaint paint5 = new SKPaint
		{
			Color = new SKColor(138, 114, 224),
			IsAntialias = true
		};
		canvas.DrawRoundRect(new SKRect(2.4f, -5.1f, 6.4f, -2.1f), 0.8f, 0.8f, paint4);
		canvas.DrawCircle(4.4f, -3.6f, 0.9f, paint5);
	}

	private static void DrawStarGlasses(SKCanvas canvas, float lookX, float lookY)
	{
		float num = Math.Clamp(lookX, -1f, 1f) * 1.4f;
		float num2 = Math.Clamp(lookY, -1f, 1f) * 0.9f;
		using SKPaint paint = new SKPaint
		{
			Color = SKColors.White,
			Style = SKPaintStyle.Stroke,
			StrokeWidth = 1.25f,
			StrokeJoin = SKStrokeJoin.Round,
			IsAntialias = true
		};
		DrawTinyStarStroke(canvas, -3.5f + num, 0.7f + num2, 3.8f, paint);
		DrawTinyStarStroke(canvas, 3.5f + num, 0.7f + num2, 3.8f, paint);
		canvas.DrawLine(-0.7f + num, 0.5f + num2, 0.7f + num, 0.5f + num2, paint);
	}

	private static void DrawTinyStar(SKCanvas canvas, float cx, float cy, float r, SKPaint paint)
	{
		using SKPath path = BuildStarPath(cx, cy, r, r * 0.48f);
		canvas.DrawPath(path, paint);
	}

	private static void DrawTinyStarStroke(SKCanvas canvas, float cx, float cy, float r, SKPaint paint)
	{
		using SKPath path = BuildStarPath(cx, cy, r, r * 0.62f);
		canvas.DrawPath(path, paint);
	}

	private static SKPath BuildStarPath(float cx, float cy, float outerR, float innerR)
	{
		SKPath sKPath = new SKPath();
		for (int i = 0; i < 10; i++)
		{
			float num = ((i % 2 == 0) ? outerR : innerR);
			float x = -(float)Math.PI / 2f + (float)i * (float)Math.PI / 5f;
			float x2 = cx + MathF.Cos(x) * num;
			float y = cy + MathF.Sin(x) * num;
			if (i == 0)
			{
				sKPath.MoveTo(x2, y);
			}
			else
			{
				sKPath.LineTo(x2, y);
			}
		}
		sKPath.Close();
		return sKPath;
	}
}
