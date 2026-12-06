namespace IslandNative.V2.Services;

public sealed record LocalShareSession(string FilePath, string FileName, string DownloadUrl, byte[] QrPngBytes);
