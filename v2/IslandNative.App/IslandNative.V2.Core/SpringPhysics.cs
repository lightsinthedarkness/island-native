using System;

namespace IslandNative.V2.Core;

public static class SpringPhysics
{
	public static SpringConfig ForShape(NotchSpring kind)
	{
		return kind switch
		{
			NotchSpring.Appear => new SpringConfig(0.24f, 0.88f), 
			NotchSpring.Expand => new SpringConfig(0.36f, 0.84f), 
			NotchSpring.Collapse => new SpringConfig(0.28f, 0.94f), 
			NotchSpring.Dismiss => new SpringConfig(0.16f, 0.98f), 
			NotchSpring.Alert => new SpringConfig(0.3f, 0.7f), 
			_ => new SpringConfig(0.44f, 0.88f), 
		};
	}

	public static SpringConfig ForHeight(NotchSpring kind)
	{
		return kind switch
		{
			NotchSpring.Appear => new SpringConfig(0.22f, 0.9f), 
			NotchSpring.Expand => new SpringConfig(0.34f, 0.86f), 
			NotchSpring.Collapse => new SpringConfig(0.26f, 0.95f), 
			NotchSpring.Dismiss => new SpringConfig(0.15f, 0.99f), 
			NotchSpring.Alert => new SpringConfig(0.28f, 0.72f), 
			_ => new SpringConfig(0.42f, 0.9f), 
		};
	}

	public static float Displacement(SpringConfig config, float t, out float velocity)
	{
		velocity = 0f;
		float num = MathF.Max(config.Response, 0.0001f);
		float num2 = MathF.Max(config.DampingFraction, 0f);
		double num3 = Math.PI * 2.0 / (double)num;
		if (t <= 0f)
		{
			return 1f;
		}
		if (num2 < 1f)
		{
			double num4 = num3 * Math.Sqrt(1.0 - (double)(num2 * num2));
			double num5 = Math.Exp((double)(0f - num2) * num3 * (double)t);
			double num6 = Math.Cos(num4 * (double)t);
			double num7 = Math.Sin(num4 * (double)t);
			double num8 = (double)num2 * num3 / num4;
			double num9 = num5 * (num6 + num8 * num7);
			double num10 = num5 * ((double)(0f - num2) * num3 * (num6 + num8 * num7) + ((0.0 - num4) * num7 + num8 * num4 * num6));
			velocity = (float)num10;
			return (float)num9;
		}
		if (Math.Abs(num2 - 1f) < 1E-06f)
		{
			double num11 = Math.Exp((0.0 - num3) * (double)t);
			double num12 = num11 * (1.0 + num3 * (double)t);
			velocity = (float)(num11 * (num3 - num3 * (1.0 + num3 * (double)t)));
			return (float)num12;
		}
		double num13 = Math.Sqrt((double)(num2 * num2) - 1.0);
		double num14 = (0.0 - num3) * ((double)num2 - num13);
		double num15 = (0.0 - num3) * ((double)num2 + num13);
		double num16 = (0.0 - num14) / (num15 - num14);
		double num17 = 1.0 - num16;
		double num18 = Math.Exp(num14 * (double)t);
		double num19 = Math.Exp(num15 * (double)t);
		velocity = (float)(num17 * num14 * num18 + num16 * num15 * num19);
		return (float)(num17 * num18 + num16 * num19);
	}
}
