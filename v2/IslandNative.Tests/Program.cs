using System;
using System.IO;
using System.Threading;
using IslandNative.V2.Core;
using IslandNative.V2.Services;
using IslandNative.V2.Views;
using SkiaSharp;

namespace IslandNative.Tests;

internal static class Program
{
    private static int _pass;
    private static int _fail;

    private static void Assert(bool cond, string name)
    {
        if (cond)
        {
            _pass++;
            Console.WriteLine($"[PASS] {name}");
        }
        else
        {
            _fail++;
            Console.WriteLine($"[FAIL] {name}");
        }
    }

    [STAThread]
    private static int Main(string[] args)
    {
        var settings = new AppSettings { NotchAutoHide = true, NotchVisible = true };
        var sm = new DynamicIslandStateMachine();

        // 1. Tucked shape must be 76x3 with radius 1.5
        sm.Tuck();
        var shape = sm.ComputeShape(settings);
        Assert(sm.CurrentSurface == IslandSurface.Tucked, "StateMachine_Tuck_SetsTuckedSurface");
        Assert(MathF.Abs(shape.Width - 76f) < 0.01f && MathF.Abs(shape.Height - 3f) < 0.01f && MathF.Abs(shape.Radius - 1.5f) < 0.01f && !shape.ShowSplitPill,
            $"StateMachine_Tucked_ShapeIs76x3 (got {shape.Width}x{shape.Height} r={shape.Radius})");

        // 2. Click-through: 100% transparent when tucked (height <= 5.5)
        var tuckedRect = new SKRect(222f, 0f, 298f, 3f);
        Assert(!NotchWindow.IsPointInsideIsland(260f, 1.5f, tuckedRect, SKRect.Empty), "ClickThrough_CenterOfTuckedBar_ReturnsFalse");
        Assert(!NotchWindow.IsPointInsideIsland(260f, 0f, tuckedRect, SKRect.Empty), "ClickThrough_TopEdgeOfTuckedBar_ReturnsFalse");
        Assert(!NotchWindow.IsPointInsideIsland(260f, 12f, tuckedRect, SKRect.Empty), "ClickThrough_BrowserTabBelowTuckedBar_ReturnsFalse");

        // 3. Normal hit-test when open (height = 36)
        var openRect = new SKRect(137f, 12f, 383f, 48f);
        Assert(NotchWindow.IsPointInsideIsland(260f, 30f, openRect, SKRect.Empty), "HitTest_OpenNotchCenter_ReturnsTrue");
        Assert(!NotchWindow.IsPointInsideIsland(10f, 30f, openRect, SKRect.Empty), "HitTest_OutsideOpenNotch_ReturnsFalse");

        // 4. Cursor-only top-edge wake logic (screen 1920x1080, centerX = 960)
        Assert(NotchWindow.ShouldWakeFromTopEdge(960, 0.0, 0, 1920, false), "TopEdgeWake_ExactTopCenter_Wakes");
        Assert(NotchWindow.ShouldWakeFromTopEdge(1050, 1.0, 0, 1920, false), "TopEdgeWake_Within95DipOfCenterAtY1_Wakes");
        Assert(!NotchWindow.ShouldWakeFromTopEdge(960, 0.0, 0, 1920, true), "TopEdgeWake_DraggingBrowserTab_DoesNotWake");
        Assert(!NotchWindow.ShouldWakeFromTopEdge(960, 2.0, 0, 1920, false), "TopEdgeWake_AtY2BelowTopEdge_DoesNotWake");
        Assert(!NotchWindow.ShouldWakeFromTopEdge(960, 14.0, 0, 1920, false), "TopEdgeWake_ClickingBrowserTabAtY14_DoesNotWake");
        Assert(!NotchWindow.ShouldWakeFromTopEdge(1200, 0.0, 0, 1920, false), "TopEdgeWake_FarFromCenter_DoesNotWake");

        // 4b. Auto-tuck when cursor moves down away from Notch
        // Window left = 700, mainPill = (137, 12, 383, 48) -> screen X in [837..1083], bottom = 48 (padded bottom = 72)
        Assert(!NotchWindow.ShouldAutoTuckOnCursorAway(IslandSurface.Idle, true, false, 960, 30, 700, openRect, SKRect.Empty), "CursorAway_InsideOpenNotch_DoesNotTuck");
        Assert(!NotchWindow.ShouldAutoTuckOnCursorAway(IslandSurface.Idle, true, false, 960, 0, 700, openRect, SKRect.Empty), "CursorAway_AtTopEdgeAboveNotch_DoesNotTuck");
        Assert(NotchWindow.ShouldAutoTuckOnCursorAway(IslandSurface.Idle, true, false, 960, 120, 700, openRect, SKRect.Empty), "CursorAway_MovedDownToBrowser_TucksImmediately");
        Assert(NotchWindow.ShouldAutoTuckOnCursorAway(IslandSurface.MediaPill, true, false, 400, 20, 700, openRect, SKRect.Empty), "CursorAway_MovedLeftToBrowserTab_TucksImmediately");
        Assert(!NotchWindow.ShouldAutoTuckOnCursorAway(IslandSurface.NotifExpanded, true, false, 960, 300, 700, openRect, SKRect.Empty), "CursorAway_NotifExpanded_DoesNotOverrideNotifTimer");
        Assert(!NotchWindow.ShouldAutoTuckOnCursorAway(IslandSurface.Idle, true, true, 960, 300, 700, openRect, SKRect.Empty), "CursorAway_WhileTypingReply_DoesNotTuck");

        // 5. Untuck -> auto-tuck cycle
        var t0 = DateTime.UtcNow;
        sm.Untuck(t0);
        Assert(sm.CurrentSurface == IslandSurface.Idle, "StateMachine_Untuck_OpensToIdle");
        sm.Tick(t0.AddSeconds(4.5), settings);
        Assert(sm.CurrentSurface == IslandSurface.Tucked, "StateMachine_AutoTucksAfterIdleTimeout");

        // 5b. Dock Ultra-Bottom Edge wake & zero-delay hide
        Assert(DockWindow.ShouldWakeFromBottomEdge(960, 1080, 1080, 750, 420, false), "DockBottomWake_ExactBottomEdge_Wakes");
        Assert(DockWindow.ShouldWakeFromBottomEdge(960, 1078.5, 1080, 750, 420, false), "DockBottomWake_Within2DipOfBottom_Wakes");
        Assert(!DockWindow.ShouldWakeFromBottomEdge(960, 1080, 1080, 750, 420, true), "DockBottomWake_WhileDragging_DoesNotWake");
        Assert(!DockWindow.ShouldWakeFromBottomEdge(960, 1074, 1080, 750, 420, false), "DockBottomWake_AboveBottomEdge_DoesNotWake");
        Assert(!DockWindow.ShouldWakeFromBottomEdge(200, 1080, 1080, 750, 420, false), "DockBottomWake_FarLeft_DoesNotWake");
        var dockPeekHidden = DockWindow.ComputeAutoHideTarget(DockBehaviorMode.Peek, false, 0, 76, 0);
        Assert(dockPeekHidden.IsHidden && dockPeekHidden.TargetSlideDip >= 70.0, "DockAutoHide_Peek_ZeroDelayHidesTo4pxMicroEdge");
        var dockOpen = DockWindow.ComputeAutoHideTarget(DockBehaviorMode.Peek, true, 0, 76, 0);
        Assert(!dockOpen.IsHidden && Math.Abs(dockOpen.TargetSlideDip) < 0.01 && Math.Abs(dockOpen.TargetOpacity - 1.0) < 0.01, "DockAutoHide_Active_OpensFully");

        // 6. Render visual PNG of Ultra-Top Edge Tucked state
        string? outPng = args.Length > 0 ? args[0] : null;
        if (!string.IsNullOrWhiteSpace(outPng))
        {
            using var media = new MediaService();
            using var fft = new AudioFftService();
            using var notifs = new NotificationService();
            using var hw = new HardwareService();
            using var td = new TdLibService();
            using var uia = new TelegramUiaService(() => false);
            var lyrics = new LyricsService();
            using var pipe = new AgentPipeService();
            var shelf = new ShelfClipboardService();
            using var hud = new SystemHudService();
            var wt = new WeatherTodoService();
            var winTracker = new WindowTrackerService();
            var bot = new BotCompanionService();
            using var devAlerts = new DeviceAlertService();
            using var privacy = new PrivacyMonitorService();
            using var share = new LocalShareService();

            var win = new NotchWindow(settings, media, fft, notifs, hw, td, uia, lyrics, pipe, shelf,
                () => { }, () => { }, () => { }, () => { },
                hud, wt, winTracker, bot, devAlerts, privacy, share);
            win.OpenTuckedForTest();
            win.RenderToPngForTest(outPng, 520, 90);
            Assert(File.Exists(outPng) && new FileInfo(outPng).Length > 200, $"VisualRender_UltraTopEdgePng_Created ({outPng})");
        }

        Console.WriteLine($"TOTAL={_pass + _fail} PASS={_pass} FAIL={_fail}");
        return _fail == 0 ? 0 : 1;
    }
}
