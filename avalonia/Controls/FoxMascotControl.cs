using System.Diagnostics;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;
using Avalonia.Threading;

namespace Corevia.Avalonia.Controls;

public enum FoxMood
{
    Idle,
    LookingAtUser,
    CoveringEyes,
    Peeking,
    Alert
}

/// <summary>
/// 1-to-1 vector canvas port of the Iced FoxMascot illustration, including
/// warm aurora glow, crescent moon, twinkling four-point stars, pulsing arc dots,
/// breathing/tail/ear twitch, natural blinking, gaze tracking, and shy/alert reactions.
/// </summary>
public sealed class FoxMascotControl : Control
{
    public static readonly StyledProperty<FoxMood> MoodProperty =
        AvaloniaProperty.Register<FoxMascotControl, FoxMood>(nameof(Mood), FoxMood.Idle);

    public static readonly StyledProperty<double> UserProgressProperty =
        AvaloniaProperty.Register<FoxMascotControl, double>(nameof(UserProgress), 0.0);

    public static readonly StyledProperty<bool> IsLightThemeProperty =
        AvaloniaProperty.Register<FoxMascotControl, bool>(nameof(IsLightTheme), false);

    public static readonly StyledProperty<double> FadeProperty =
        AvaloniaProperty.Register<FoxMascotControl, double>(nameof(Fade), 1.0);

    public FoxMood Mood
    {
        get => GetValue(MoodProperty);
        set => SetValue(MoodProperty, value);
    }

    public double UserProgress
    {
        get => GetValue(UserProgressProperty);
        set => SetValue(UserProgressProperty, value);
    }

    public bool IsLightTheme
    {
        get => GetValue(IsLightThemeProperty);
        set => SetValue(IsLightThemeProperty, value);
    }

    public double Fade
    {
        get => GetValue(FadeProperty);
        set => SetValue(FadeProperty, value);
    }

    private readonly Stopwatch _clock = Stopwatch.StartNew();
    private DispatcherTimer? _timer;
    private double _lastTickS;
    private float _leftClosed;
    private float _rightClosed;
    private float _shy;
    private float _alert;

    static FoxMascotControl()
    {
        AffectsRender<FoxMascotControl>(MoodProperty, UserProgressProperty, IsLightThemeProperty, FadeProperty);
    }

    protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
    {
        base.OnAttachedToVisualTree(e);
        _lastTickS = _clock.Elapsed.TotalSeconds;
        _timer = new DispatcherTimer(TimeSpan.FromMilliseconds(16), DispatcherPriority.Render, OnTick);
        _timer.Start();
    }

    protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
    {
        _timer?.Stop();
        _timer = null;
        base.OnDetachedFromVisualTree(e);
    }

    private void OnTick(object? sender, EventArgs e)
    {
        var nowS = _clock.Elapsed.TotalSeconds;
        var dt = (float)Math.Clamp(nowS - _lastTickS, 0.001, 0.05);
        _lastTickS = nowS;

        var (tLeft, tRight, tShy, tAlert) = Mood switch
        {
            FoxMood.CoveringEyes => (1f, 1f, 1f, 0f),
            FoxMood.Peeking => (1f, 0f, 0f, 0f),
            FoxMood.Alert => (0f, 0f, 0f, 1f),
            _ => (0f, 0f, 0f, 0f)
        };

        var kFast = 1f - MathF.Exp(-dt * 12f);
        var kShy = 1f - MathF.Exp(-dt * 9.5f);
        _leftClosed += (tLeft - _leftClosed) * kFast;
        _rightClosed += (tRight - _rightClosed) * kFast;
        _shy += (tShy - _shy) * kShy;
        _alert += (tAlert - _alert) * kFast;

        InvalidateVisual();
    }

    public override void Render(DrawingContext ctx)
    {
        base.Render(ctx);
        var bounds = Bounds;
        if (bounds.Width <= 1 || bounds.Height <= 1) return;

        var a = (float)Math.Clamp(Fade, 0.0, 1.0);
        if (a <= 0.001f) return;

        var w = (float)bounds.Width;
        var h = (float)bounds.Height;
        var s = MathF.Min(w / 320f, h / 290f);
        var ox = (w - 320f * s) * 0.5f;
        var oy = (h - 290f * s) * 0.5f;

        Point P(float x, float y) => new(ox + x * s, oy + y * s);

        var light = IsLightTheme;
        var t = (float)_clock.Elapsed.TotalSeconds;
        var userProg = (float)Math.Clamp(UserProgress, 0.0, 1.0);

        var breath = MathF.Sin(t * 1.65f) * 2.1f;
        var headBob = breath + _shy * 5.0f;
        var headTiltX = -_shy * 3.5f + userProg * 2.5f * (1f - _shy);
        var tailSpeed = Mood == FoxMood.LookingAtUser ? 3.1f : 1.45f;
        var tailSway = MathF.Sin(t * tailSpeed) * (5.5f - _shy * 2.5f);

        var cycEar = t % 5.6f;
        var earTwitch = cycEar > 5.2f ? MathF.Sin((cycEar - 5.2f) / 0.4f * MathF.PI) * 4.5f : 0f;

        var cycBlink = t % 4.3f;
        var naturalBlink = cycBlink > 4.12f ? MathF.Sin((cycBlink - 4.12f) / 0.18f * MathF.PI) : 0f;

        // Soft radial sunset aurora behind the fox (no hard circular edge)
        ctx.DrawEllipse(SoftAuroraBrush(light ? 0xD9775720u : 0xD977572Au, a), null, P(160f, 154f), 118f * s, 118f * s);
        ctx.DrawEllipse(SoftAuroraBrush(light ? 0xD99B381Cu : 0xEAB35424u, a), null, P(116f, 132f), 78f * s, 78f * s);
        ctx.DrawEllipse(SoftAuroraBrush(light ? 0xC4566A18u : 0xD46A7E20u, a), null, P(208f, 118f), 66f * s, 66f * s);
        ctx.DrawEllipse(SoftAuroraBrush(light ? 0x5A8A6C16u : 0x7FA88C1Cu, a), null, P(128f, 198f), 58f * s, 58f * s);

        // 17 pulsing arc dots
        uint[] arcPalette = light
            ? [0xC25937u, 0xC88E2Eu, 0xB8536Au, 0x4C8262u]
            : [0xE88C6Du, 0xF2C97Du, 0xE58FA0u, 0x94C2A3u];

        for (int i = 0; i < 17; i++)
        {
            var frac = i / 16f;
            var angle = -MathF.PI * 0.92f + frac * MathF.PI * 0.84f;
            var r = 114f;
            var dx = 160f + MathF.Cos(angle) * r;
            var dy = 158f + MathF.Sin(angle) * r;
            var edgeFade = MathF.Sin(frac * MathF.PI);
            var pulse = 0.65f + 0.35f * MathF.Sin(t * 1.4f + i * 0.45f);
            var dotR = (1.3f + 1.2f * edgeFade) * s;
            var dotCol = arcPalette[i % arcPalette.Length];
            ctx.DrawEllipse(FadedRgbBrush(dotCol, 0.42f * edgeFade * pulse * a), null, P(dx, dy), dotR, dotR);
        }

        // Crescent moon
        var moonBrush = FadedRgbBrush(light ? 0xC78A2Cu : 0xF6DDA4u, 0.72f * a);
        DrawClosedPath(ctx, moonBrush, g =>
        {
            g.BeginFigure(P(64f, 56f), true);
            g.CubicBezierTo(P(50f, 62f), P(50f, 82f), P(66f, 86f));
            g.CubicBezierTo(P(56f, 78f), P(57f, 64f), P(64f, 56f));
            g.EndFigure(true);
        });

        // 3 four-point twinkling stars
        var star1 = 0.45f + 0.55f * (MathF.Sin(t * 1.8f) * 0.5f + 0.5f);
        var star2 = 0.45f + 0.55f * (MathF.Sin(t * 1.5f + 2.1f) * 0.5f + 0.5f);
        var star3 = 0.40f + 0.60f * (MathF.Sin(t * 2.1f + 4.0f) * 0.5f + 0.5f);
        var pt1 = P(254f, 70f + MathF.Sin(t * 1.1f) * 2.0f);
        var pt2 = P(84f, 96f + MathF.Sin(t * 0.9f + 1.2f) * 2.0f);
        var pt3 = P(266f, 146f + MathF.Sin(t * 1.2f + 2.5f) * 2.0f);

        DrawFourPointStar(ctx, pt1.X, pt1.Y, 7.5 * s, FadedRgbBrush(light ? 0xC88E2Eu : 0xF6DC94u, 0.80f * star1 * a));
        DrawFourPointStar(ctx, pt2.X, pt2.Y, 5.2 * s, FadedRgbBrush(light ? 0xB8536Au : 0xED9AA8u, 0.74f * star2 * a));
        DrawFourPointStar(ctx, pt3.X, pt3.Y, 4.8 * s, FadedRgbBrush(light ? 0x4C8262u : 0x94C7A6u, 0.72f * star3 * a));

        // 3 floating dots
        ctx.DrawEllipse(FadedRgbBrush(light ? 0xC25937u : 0xF2AB88u, 0.44f * a), null, P(56f, 168f + MathF.Cos(t * 1.0f) * 3.0f), 3.2f * s, 3.2f * s);
        ctx.DrawEllipse(FadedRgbBrush(light ? 0xC89A48u : 0xEBD292u, 0.44f * a), null, P(236f, 196f + MathF.Sin(t * 1.3f + 1.0f) * 2.5f), 2.8f * s, 2.8f * s);
        ctx.DrawEllipse(FadedRgbBrush(light ? 0x9B648Au : 0xCFA0C4u, 0.42f * a), null, P(248f, 110f + MathF.Cos(t * 0.8f + 2.0f) * 2.5f), 2.4f * s, 2.4f * s);

        // Cushion & ground shadow
        DrawClosedPath(ctx, FadedBrush(light ? 0xC2593722u : 0x7A3F303Cu, a), g =>
        {
            g.BeginFigure(P(76f, 248f), true);
            g.CubicBezierTo(P(106f, 234f), P(214f, 234f), P(244f, 248f));
            g.CubicBezierTo(P(214f, 260f), P(106f, 260f), P(76f, 248f));
            g.EndFigure(true);
        });
        DrawClosedPath(ctx, FadedBrush(light ? 0x2818121Au : 0x00000048u, a), g =>
        {
            g.BeginFigure(P(106f, 247f), true);
            g.CubicBezierTo(P(126f, 240f), P(194f, 240f), P(214f, 247f));
            g.CubicBezierTo(P(194f, 254f), P(126f, 254f), P(106f, 247f));
            g.EndFigure(true);
        });

        // Palette
        var furMain = FadedRgbBrush(0xD97757u, a);
        var furDark = FadedRgbBrush(0xB85A3Du, a);
        var furDeep = FadedRgbBrush(0x8D412Bu, a);
        var cream = FadedRgbBrush(0xF6EEE6u, a);
        var earInner = FadedRgbBrush(0xF2D3C4u, a);
        var charcoal = FadedRgbBrush(0x26201Eu, a);
        var white = FadedRgbBrush(0xFFFFFFu, a);
        var collar = FadedRgbBrush(0x3A3230u, a);
        var collarTag = FadedRgbBrush(0xEAB676u, a);

        // Tail & cream tip
        var tx = 238f + tailSway - _shy * 5.0f;
        var ty = 152f - tailSway * 0.35f + _shy * 6.0f;
        DrawClosedPath(ctx, furDark, g =>
        {
            g.BeginFigure(P(192f, 214f), true);
            g.CubicBezierTo(P(244f + tailSway * 0.4f, 218f), P(260f + tailSway * 0.7f, 174f), P(tx, ty));
            g.CubicBezierTo(P(tx - 16f, ty - 14f), P(206f, 158f), P(206f, 184f));
            g.CubicBezierTo(P(202f, 198f), P(192f, 204f), P(188f, 214f));
            g.EndFigure(true);
        });
        DrawClosedPath(ctx, cream, g =>
        {
            g.BeginFigure(P(tx, ty), true);
            g.CubicBezierTo(P(tx + 11f, ty + 10f), P(tx + 9f, ty + 24f), P(tx - 2f, ty + 32f));
            g.CubicBezierTo(P(tx - 12f, ty + 24f), P(tx - 14f, ty + 10f), P(tx, ty));
            g.EndFigure(true);
        });

        // Body & chest
        var bodyTop = 178f + breath * 0.6f;
        DrawClosedPath(ctx, furMain, g =>
        {
            g.BeginFigure(P(122f, bodyTop), true);
            g.CubicBezierTo(P(106f, 208f), P(110f, 244f), P(160f, 246f));
            g.CubicBezierTo(P(210f, 244f), P(214f, 208f), P(198f, bodyTop));
            g.EndFigure(true);
        });
        DrawClosedPath(ctx, cream, g =>
        {
            g.BeginFigure(P(137f, bodyTop + 4f), true);
            g.CubicBezierTo(P(132f, 208f), P(142f, 234f), P(160f, 236f));
            g.CubicBezierTo(P(178f, 234f), P(188f, 208f), P(183f, bodyTop + 4f));
            g.EndFigure(true);
        });

        // Legs
        DrawClosedPath(ctx, furDark, g =>
        {
            g.BeginFigure(P(132f, 204f + breath * 0.4f), true);
            g.CubicBezierTo(P(130f, 222f), P(134f, 236f), P(142f, 244f));
            g.LineTo(P(154f, 244f));
            g.CubicBezierTo(P(154f, 230f), P(150f, 214f), P(144f, 204f + breath * 0.4f));
            g.EndFigure(true);
        });
        DrawClosedPath(ctx, furDark, g =>
        {
            g.BeginFigure(P(188f, 204f + breath * 0.4f), true);
            g.CubicBezierTo(P(190f, 222f), P(186f, 236f), P(178f, 244f));
            g.LineTo(P(166f, 244f));
            g.CubicBezierTo(P(166f, 230f), P(170f, 214f), P(176f, 204f + breath * 0.4f));
            g.EndFigure(true);
        });

        // Paws
        foreach (var px in new[] { 145f, 175f })
        {
            var topLeft = P(px - 10.5f, 236f);
            ctx.DrawRectangle(furDeep, null, new RoundedRect(new Rect(topLeft.X, topLeft.Y, 21f * s, 12f * s), 6f * s));
            ctx.DrawEllipse(cream, null, P(px - 3f, 243f), 1.4f * s, 1.4f * s);
            ctx.DrawEllipse(cream, null, P(px + 3f, 243f), 1.4f * s, 1.4f * s);
        }

        // Collar & tag
        var collarY = 179f + breath * 0.7f;
        var collarPen = new Pen(collar, 5.5 * s, lineCap: PenLineCap.Round);
        DrawOpenPath(ctx, collarPen, g =>
        {
            g.BeginFigure(P(128f, collarY), false);
            g.CubicBezierTo(P(144f, collarY + 10f), P(176f, collarY + 10f), P(192f, collarY));
            g.EndFigure(false);
        });
        ctx.DrawEllipse(collarTag, null, P(160f, collarY + 11f), 4.2f * s, 4.2f * s);

        // Head & Ears
        var hx = headTiltX;
        var hy = headBob;
        var leftEarDrop = _alert * 7.5f + _shy * 6.0f;
        var rightEarDrop = _alert * 7.5f + _shy * 6.0f - earTwitch;

        DrawClosedPath(ctx, furDark, g =>
        {
            g.BeginFigure(P(116f + hx, 122f + hy), true);
            g.LineTo(P(101f + hx - leftEarDrop * 0.6f, 68f + hy + leftEarDrop));
            g.CubicBezierTo(P(103f + hx - leftEarDrop * 0.3f, 62f + hy + leftEarDrop), P(112f + hx, 62f + hy + leftEarDrop), P(142f + hx, 96f + hy));
            g.EndFigure(true);
        });
        DrawClosedPath(ctx, earInner, g =>
        {
            g.BeginFigure(P(118f + hx, 114f + hy), true);
            g.LineTo(P(109f + hx - leftEarDrop * 0.4f, 79f + hy + leftEarDrop));
            g.LineTo(P(134f + hx, 98f + hy));
            g.EndFigure(true);
        });

        DrawClosedPath(ctx, furDark, g =>
        {
            g.BeginFigure(P(204f + hx, 122f + hy), true);
            g.LineTo(P(219f + hx + rightEarDrop * 0.6f, 68f + hy + rightEarDrop));
            g.CubicBezierTo(P(217f + hx + rightEarDrop * 0.3f, 62f + hy + rightEarDrop), P(208f + hx, 62f + hy + rightEarDrop), P(178f + hx, 96f + hy));
            g.EndFigure(true);
        });
        DrawClosedPath(ctx, earInner, g =>
        {
            g.BeginFigure(P(202f + hx, 114f + hy), true);
            g.LineTo(P(211f + hx + rightEarDrop * 0.4f, 79f + hy + rightEarDrop));
            g.LineTo(P(186f + hx, 98f + hy));
            g.EndFigure(true);
        });

        // Head
        DrawClosedPath(ctx, furMain, g =>
        {
            g.BeginFigure(P(160f + hx, 88f + hy), true);
            g.CubicBezierTo(P(198f + hx, 88f + hy), P(222f + hx, 114f + hy), P(216f + hx, 146f + hy));
            g.CubicBezierTo(P(210f + hx, 168f + hy), P(182f + hx, 184f + hy), P(160f + hx, 184f + hy));
            g.CubicBezierTo(P(138f + hx, 184f + hy), P(110f + hx, 168f + hy), P(104f + hx, 146f + hy));
            g.CubicBezierTo(P(98f + hx, 114f + hy), P(122f + hx, 88f + hy), P(160f + hx, 88f + hy));
            g.EndFigure(true);
        });

        // Cheeks
        DrawClosedPath(ctx, cream, g =>
        {
            g.BeginFigure(P(104f + hx, 146f + hy), true);
            g.CubicBezierTo(P(116f + hx, 136f + hy), P(142f + hx, 142f + hy), P(160f + hx, 158f + hy));
            g.LineTo(P(160f + hx, 184f + hy));
            g.CubicBezierTo(P(136f + hx, 184f + hy), P(110f + hx, 168f + hy), P(104f + hx, 146f + hy));
            g.EndFigure(true);
        });
        DrawClosedPath(ctx, cream, g =>
        {
            g.BeginFigure(P(216f + hx, 146f + hy), true);
            g.CubicBezierTo(P(204f + hx, 136f + hy), P(178f + hx, 142f + hy), P(160f + hx, 158f + hy));
            g.LineTo(P(160f + hx, 184f + hy));
            g.CubicBezierTo(P(184f + hx, 184f + hy), P(210f + hx, 168f + hy), P(216f + hx, 146f + hy));
            g.EndFigure(true);
        });

        // Shy blush
        var blushAlpha = 0.42f * _shy * a;
        if (blushAlpha > 0.005f)
        {
            var blush = FadedRgbBrush(0xF46B78u, blushAlpha);
            ctx.DrawEllipse(blush, null, P(123f + hx, 151f + hy), 6.8f * s, 6.8f * s);
            ctx.DrawEllipse(blush, null, P(197f + hx, 151f + hy), 6.8f * s, 6.8f * s);
        }

        // Tuft
        DrawClosedPath(ctx, furMain, g =>
        {
            g.BeginFigure(P(154f + hx, 90f + hy), true);
            g.LineTo(P(160f + hx, 79f + hy));
            g.LineTo(P(166f + hx, 90f + hy));
            g.EndFigure(true);
        });

        // Gaze & Eyes
        var gazeX = Mood switch
        {
            FoxMood.LookingAtUser => 2.2f + userProg * 1.4f,
            FoxMood.Idle or FoxMood.Peeking => 1.6f,
            _ => 0f
        };
        var gazeY = Mood == FoxMood.LookingAtUser ? 0.8f : 0f;

        var leftClose = MathF.Max(_leftClosed, naturalBlink * (1f - _alert));
        var rightClose = MathF.Max(_rightClosed, naturalBlink * (1f - _alert));

        void DrawEye(float cx, float cy, float closed, bool isLeft)
        {
            var openness = Math.Clamp(1f - closed, 0f, 1f);
            if (openness > 0.16f)
            {
                var ry = 6.3f * openness;
                var rx = 6.2f;
                DrawClosedPath(ctx, charcoal, g =>
                {
                    g.BeginFigure(P(cx - rx, cy), true);
                    g.CubicBezierTo(P(cx - rx, cy - ry * 1.32f), P(cx + rx, cy - ry * 1.32f), P(cx + rx, cy));
                    g.CubicBezierTo(P(cx + rx, cy + ry * 1.32f), P(cx - rx, cy + ry * 1.32f), P(cx - rx, cy));
                    g.EndFigure(true);
                });
                if (openness > 0.42f)
                {
                    var hl = Math.Clamp((openness - 0.42f) / 0.58f, 0f, 1f);
                    ctx.DrawEllipse(white, null, P(cx + 1.8f + gazeX * 0.45f, cy - 2.0f * openness + gazeY * 0.4f), 2.1f * hl * s, 2.1f * hl * s);
                    ctx.DrawEllipse(white, null, P(cx - 1.8f + gazeX * 0.2f, cy + 1.8f * openness), 1.0f * hl * s, 1.0f * hl * s);
                }
            }
            else
            {
                var lidPen = new Pen(charcoal, 2.0 * s, lineCap: PenLineCap.Round);
                DrawOpenPath(ctx, lidPen, g =>
                {
                    g.BeginFigure(P(cx - 6.0f, cy), false);
                    g.CubicBezierTo(P(cx - 2.4f, cy + 3.8f), P(cx + 2.4f, cy + 3.8f), P(cx + 6.0f, cy));
                    g.EndFigure(false);
                });
                var lashDir = isLeft ? -1f : 1f;
                var lashPen = new Pen(charcoal, 1.5 * s, lineCap: PenLineCap.Round);
                ctx.DrawLine(lashPen, P(cx + lashDir * 5.6f, cy + 0.4f), P(cx + lashDir * 7.6f, cy - 1.2f));
            }
        }

        DrawEye(136f + hx + gazeX * 0.35f, 135f + hy, leftClose, true);
        DrawEye(184f + hx + gazeX * 0.35f, 135f + hy, rightClose, false);

        // Alert eyebrows
        if (_alert > 0.02f)
        {
            var browPen = new Pen(FadedRgbBrush(0x8D412Bu, a * _alert), 2.2 * s, lineCap: PenLineCap.Round);
            ctx.DrawLine(browPen, P(127f + hx, 123f + hy), P(142f + hx, 119f + hy));
            ctx.DrawLine(browPen, P(193f + hx, 123f + hy), P(178f + hx, 119f + hy));
        }

        // Nose & highlight
        DrawClosedPath(ctx, charcoal, g =>
        {
            g.BeginFigure(P(153.5f + hx, 155f + hy), true);
            g.CubicBezierTo(P(156f + hx, 151.5f + hy), P(164f + hx, 151.5f + hy), P(166.5f + hx, 155f + hy));
            g.CubicBezierTo(P(164f + hx, 161f + hy), P(156f + hx, 161f + hy), P(153.5f + hx, 155f + hy));
            g.EndFigure(true);
        });
        ctx.DrawEllipse(white, null, P(158f + hx, 154f + hy), 1.2f * s, 1.2f * s);

        // Mouth
        var mouthPen = new Pen(charcoal, 1.7 * s, lineCap: PenLineCap.Round);
        if (_alert > 0.5f)
        {
            ctx.DrawEllipse(null, mouthPen, P(160f + hx, 168f + hy), 3.2f * s, 3.2f * s);
        }
        else
        {
            DrawOpenPath(ctx, mouthPen, g =>
            {
                g.BeginFigure(P(151f + hx, 165f + hy), false);
                g.CubicBezierTo(P(155f + hx, 170.5f + hy), P(165f + hx, 170.5f + hy), P(169f + hx, 165f + hy));
                g.EndFigure(false);
            });
        }
    }

    private static void DrawFourPointStar(DrawingContext ctx, double cx, double cy, double r, IBrush brush)
    {
        var ir = r * 0.28;
        DrawClosedPath(ctx, brush, g =>
        {
            g.BeginFigure(new Point(cx, cy - r), true);
            g.QuadraticBezierTo(new Point(cx + ir, cy - ir), new Point(cx + r, cy));
            g.QuadraticBezierTo(new Point(cx + ir, cy + ir), new Point(cx, cy + r));
            g.QuadraticBezierTo(new Point(cx - ir, cy + ir), new Point(cx - r, cy));
            g.QuadraticBezierTo(new Point(cx - ir, cy - ir), new Point(cx, cy - r));
            g.EndFigure(true);
        });
    }

    private static void DrawClosedPath(DrawingContext ctx, IBrush brush, Action<StreamGeometryContext> build)
    {
        var geo = new StreamGeometry();
        using (var g = geo.Open())
            build(g);
        ctx.DrawGeometry(brush, null, geo);
    }

    private static void DrawOpenPath(DrawingContext ctx, IPen pen, Action<StreamGeometryContext> build)
    {
        var geo = new StreamGeometry();
        using (var g = geo.Open())
            build(g);
        ctx.DrawGeometry(null, pen, geo);
    }

    private static SolidColorBrush FadedRgbBrush(uint rgbHex, float alpha)
    {
        var a = (byte)Math.Clamp(alpha * 255f, 0f, 255f);
        return new SolidColorBrush(Color.FromArgb(a, (byte)(rgbHex >> 16), (byte)(rgbHex >> 8), (byte)rgbHex));
    }

    private static RadialGradientBrush SoftAuroraBrush(uint rgbaHex, float alpha)
    {
        var baseA = (rgbaHex & 0xFFu) / 255f;
        var aCenter = (byte)Math.Clamp(baseA * alpha * 255f, 0f, 255f);
        var aMid = (byte)Math.Clamp(baseA * 0.45f * alpha * 255f, 0f, 255f);
        var r = (byte)(rgbaHex >> 24);
        var g = (byte)(rgbaHex >> 16);
        var b = (byte)(rgbaHex >> 8);
        var brush = new RadialGradientBrush
        {
            Center = new RelativePoint(0.5, 0.5, RelativeUnit.Relative),
            GradientOrigin = new RelativePoint(0.5, 0.5, RelativeUnit.Relative),
            RadiusX = new RelativeScalar(0.5, RelativeUnit.Relative),
            RadiusY = new RelativeScalar(0.5, RelativeUnit.Relative)
        };
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(aCenter, r, g, b), 0.0));
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(aMid, r, g, b), 0.55));
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(0, r, g, b), 1.0));
        return brush;
    }

    private static SolidColorBrush FadedBrush(uint rgbaHex, float alpha)
    {
        var baseA = (rgbaHex & 0xFFu) / 255f;
        var a = (byte)Math.Clamp(baseA * alpha * 255f, 0f, 255f);
        return new SolidColorBrush(Color.FromArgb(a, (byte)(rgbaHex >> 24), (byte)(rgbaHex >> 16), (byte)(rgbaHex >> 8)));
    }
}
