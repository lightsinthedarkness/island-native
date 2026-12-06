namespace IslandNative.V2.Core;

public readonly record struct BotRenderState(BotMascotStyle ResolvedCharacter, float TimeSec, float LookX, float LookY, float AudioEnergy, bool IsHappy, bool IsWaving, bool IsMusicPlaying, bool IsSleeping = false, bool IsCelebrating = false);
