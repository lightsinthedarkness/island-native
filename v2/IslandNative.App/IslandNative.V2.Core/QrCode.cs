using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Text;

namespace IslandNative.V2.Core;

public static class QrCode
{
	private const int Size = 37;

	private const int DataCodewords = 86;

	private const int BlockData = 43;

	private const int BlockEcc = 24;

	private const int MaxBytes = 84;

	private const int FormatBits = 21522;

	public static bool[,]? Matrix(string text, out int size)
	{
		size = 0;
		byte[] bytes = Encoding.UTF8.GetBytes(text ?? "");
		if (bytes.Length == 0 || bytes.Length > 84)
		{
			return null;
		}
		bool[] array = new bool[688];
		int pos = 0;
		Put(array, ref pos, 4, 4);
		Put(array, ref pos, bytes.Length, 8);
		for (int i = 0; i < bytes.Length; i++)
		{
			Put(array, ref pos, bytes[i], 8);
		}
		int num = array.Length - pos;
		pos += ((num < 4) ? num : 4);
		pos = (pos + 7) & -8;
		int num2 = 0;
		while (pos < array.Length)
		{
			Put(array, ref pos, ((num2 & 1) == 0) ? 236 : 17, 8);
			num2++;
		}
		byte[] array2 = new byte[86];
		for (int j = 0; j < 86; j++)
		{
			int num3 = 0;
			for (int k = 0; k < 8; k++)
			{
				if (array[j * 8 + k])
				{
					num3 |= 1 << 7 - k;
				}
			}
			array2[j] = (byte)num3;
		}
		byte[] divisor = Divisor(24);
		byte[][] array3 = new byte[2][];
		for (int l = 0; l < 2; l++)
		{
			byte[] array4 = new byte[43];
			Array.Copy(array2, l * 43, array4, 0, 43);
			array3[l] = Remainder(array4, divisor);
		}
		byte[] array5 = new byte[134];
		int num4 = 0;
		for (int m = 0; m < 43; m++)
		{
			for (int n = 0; n < 2; n++)
			{
				array5[num4++] = array2[n * 43 + m];
			}
		}
		for (int num5 = 0; num5 < 24; num5++)
		{
			for (int num6 = 0; num6 < 2; num6++)
			{
				array5[num4++] = array3[num6][num5];
			}
		}
		bool[,] array6 = new bool[37, 37];
		bool[,] array7 = new bool[37, 37];
		for (int num7 = 0; num7 < 37; num7++)
		{
			Fn(array6, array7, 6, num7, (num7 & 1) == 0);
			Fn(array6, array7, num7, 6, (num7 & 1) == 0);
		}
		Finder(array6, array7, 3, 3);
		Finder(array6, array7, 33, 3);
		Finder(array6, array7, 3, 33);
		Align(array6, array7, 30, 30);
		for (int num8 = 0; num8 <= 5; num8++)
		{
			Fn(array6, array7, 8, num8, Bit(21522, num8));
		}
		Fn(array6, array7, 8, 7, Bit(21522, 6));
		Fn(array6, array7, 8, 8, Bit(21522, 7));
		Fn(array6, array7, 7, 8, Bit(21522, 8));
		for (int num9 = 9; num9 < 15; num9++)
		{
			Fn(array6, array7, 14 - num9, 8, Bit(21522, num9));
		}
		for (int num10 = 0; num10 < 8; num10++)
		{
			Fn(array6, array7, 36 - num10, 8, Bit(21522, num10));
		}
		for (int num11 = 8; num11 < 15; num11++)
		{
			Fn(array6, array7, 8, 22 + num11, Bit(21522, num11));
		}
		Fn(array6, array7, 8, 29, dark: true);
		int num12 = 0;
		for (int num13 = 36; num13 >= 1; num13 -= 2)
		{
			if (num13 == 6)
			{
				num13 = 5;
			}
			bool flag = ((num13 + 1) & 2) == 0;
			for (int num14 = 0; num14 < 37; num14++)
			{
				int num15 = (flag ? (36 - num14) : num14);
				for (int num16 = 0; num16 < 2; num16++)
				{
					int num17 = num13 - num16;
					if (!array7[num15, num17])
					{
						bool flag2 = false;
						if (num12 < array5.Length * 8)
						{
							flag2 = ((array5[num12 >> 3] >> 7 - (num12 & 7)) & 1) != 0;
							num12++;
						}
						if (((num15 + num17) & 1) == 0)
						{
							flag2 = !flag2;
						}
						array6[num15, num17] = flag2;
					}
				}
			}
		}
		size = 37;
		return array6;
	}

	public static byte[]? RenderPng(string text, int modulePx = 6)
	{
		int size;
		bool[,] array = Matrix(text, out size);
		if (array == null)
		{
			return null;
		}
		if (modulePx < 1)
		{
			modulePx = 6;
		}
		int num = (size + 8) * modulePx;
		using Bitmap bitmap = new Bitmap(num, num);
		using (Graphics graphics = Graphics.FromImage(bitmap))
		{
			graphics.Clear(Color.White);
			using SolidBrush brush = new SolidBrush(Color.Black);
			for (int i = 0; i < size; i++)
			{
				for (int j = 0; j < size; j++)
				{
					if (array[i, j])
					{
						graphics.FillRectangle(brush, (j + 4) * modulePx, (i + 4) * modulePx, modulePx, modulePx);
					}
				}
			}
		}
		using MemoryStream memoryStream = new MemoryStream();
		bitmap.Save(memoryStream, ImageFormat.Png);
		return memoryStream.ToArray();
	}

	private static void Put(bool[] bits, ref int pos, int value, int count)
	{
		for (int num = count - 1; num >= 0; num--)
		{
			bits[pos++] = ((value >> num) & 1) != 0;
		}
	}

	private static bool Bit(int value, int index)
	{
		return ((value >> index) & 1) != 0;
	}

	private static void Fn(bool[,] m, bool[,] fn, int x, int y, bool dark)
	{
		if (x >= 0 && y >= 0 && x < 37 && y < 37)
		{
			m[y, x] = dark;
			fn[y, x] = true;
		}
	}

	private static void Finder(bool[,] m, bool[,] fn, int cx, int cy)
	{
		for (int i = -4; i <= 4; i++)
		{
			for (int j = -4; j <= 4; j++)
			{
				int num = Math.Max(Math.Abs(j), Math.Abs(i));
				Fn(m, fn, cx + j, cy + i, num != 2 && num != 4);
			}
		}
	}

	private static void Align(bool[,] m, bool[,] fn, int cx, int cy)
	{
		for (int i = -2; i <= 2; i++)
		{
			for (int j = -2; j <= 2; j++)
			{
				Fn(m, fn, cx + j, cy + i, Math.Max(Math.Abs(j), Math.Abs(i)) != 1);
			}
		}
	}

	private static int Mul(int x, int y)
	{
		int num = 0;
		for (int num2 = 7; num2 >= 0; num2--)
		{
			num = (num << 1) ^ ((num >> 7) * 285);
			num ^= ((y >> num2) & 1) * x;
		}
		return num;
	}

	private static byte[] Divisor(int degree)
	{
		byte[] array = new byte[degree];
		array[degree - 1] = 1;
		int num = 1;
		for (int i = 0; i < degree; i++)
		{
			for (int j = 0; j < array.Length; j++)
			{
				array[j] = (byte)Mul(array[j], num);
				if (j + 1 < array.Length)
				{
					array[j] ^= array[j + 1];
				}
			}
			num = Mul(num, 2);
		}
		return array;
	}

	private static byte[] Remainder(byte[] data, byte[] divisor)
	{
		byte[] array = new byte[divisor.Length];
		for (int i = 0; i < data.Length; i++)
		{
			int y = data[i] ^ array[0];
			Array.Copy(array, 1, array, 0, array.Length - 1);
			array[^1] = 0;
			for (int j = 0; j < array.Length; j++)
			{
				array[j] ^= (byte)Mul(divisor[j], y);
			}
		}
		return array;
	}
}
