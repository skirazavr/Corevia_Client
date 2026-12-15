using Avalonia;
using Avalonia.Animation.Easings;
using Avalonia.Rendering.Composition;
using Avalonia.Threading;

namespace Corevia.Avalonia.Animations;

/// <summary>
/// GPU-composited macOS (CoreAnimation / SwiftUI) motion primitives using Avalonia CompositionVisual.
/// Animates Opacity, Scale, Offset, and RotationAngle directly on the GPU compositor with zero layout reflow.
/// </summary>
public static class MacOsMotion
{
    private static readonly SplineEasing AppleEaseOut = new(0.22, 1.0, 0.36, 1.0);
    private static readonly SplineEasing AppleSheetEase = new(0.16, 1.0, 0.30, 1.0);
    private static readonly SplineEasing AppleEaseInOut = new(0.42, 0.0, 0.58, 1.0);

    public static void AnimatePageEnter(Visual visual)
    {
        var comp = ElementComposition.GetElementVisual(visual);
        if (comp is null) return;

        var compositor = comp.Compositor;
        var bounds = visual.Bounds;
        if (bounds.Width > 0 && bounds.Height > 0)
            comp.CenterPoint = new System.Numerics.Vector3((float)(bounds.Width * 0.5), (float)(bounds.Height * 0.5), 0f);

        var opacityAnim = compositor.CreateScalarKeyFrameAnimation();
        opacityAnim.Duration = TimeSpan.FromMilliseconds(210);
        opacityAnim.InsertKeyFrame(0f, 0f);
        opacityAnim.InsertKeyFrame(1f, 1f, AppleEaseOut);

        var scaleAnim = compositor.CreateVector3KeyFrameAnimation();
        scaleAnim.Duration = TimeSpan.FromMilliseconds(210);
        scaleAnim.InsertKeyFrame(0f, new System.Numerics.Vector3(0.992f, 0.992f, 1f));
        scaleAnim.InsertKeyFrame(1f, System.Numerics.Vector3.One, AppleEaseOut);

        comp.StartAnimation("Opacity", opacityAnim);
        comp.StartAnimation("Scale", scaleAnim);
    }

    public static void AnimateModalSheetOpen(Visual card, Visual? scrim = null)
    {
        if (scrim is not null)
        {
            var scrimComp = ElementComposition.GetElementVisual(scrim);
            if (scrimComp is not null)
            {
                var sAnim = scrimComp.Compositor.CreateScalarKeyFrameAnimation();
                sAnim.Duration = TimeSpan.FromMilliseconds(220);
                sAnim.InsertKeyFrame(0f, 0f);
                sAnim.InsertKeyFrame(1f, 1f, AppleEaseOut);
                scrimComp.StartAnimation("Opacity", sAnim);
            }
        }

        var comp = ElementComposition.GetElementVisual(card);
        if (comp is null) return;

        var compositor = comp.Compositor;
        var bounds = card.Bounds;
        if (bounds.Width > 0 && bounds.Height > 0)
            comp.CenterPoint = new System.Numerics.Vector3((float)(bounds.Width * 0.5), 0f, 0f);

        var opacityAnim = compositor.CreateScalarKeyFrameAnimation();
        opacityAnim.Duration = TimeSpan.FromMilliseconds(260);
        opacityAnim.InsertKeyFrame(0f, 0f);
        opacityAnim.InsertKeyFrame(1f, 1f, AppleSheetEase);

        var offsetAnim = compositor.CreateVector3KeyFrameAnimation();
        offsetAnim.Duration = TimeSpan.FromMilliseconds(280);
        offsetAnim.InsertKeyFrame(0f, new System.Numerics.Vector3(0f, -26f, 0f));
        offsetAnim.InsertKeyFrame(1f, System.Numerics.Vector3.Zero, AppleSheetEase);

        var scaleAnim = compositor.CreateVector3KeyFrameAnimation();
        scaleAnim.Duration = TimeSpan.FromMilliseconds(280);
        scaleAnim.InsertKeyFrame(0f, new System.Numerics.Vector3(0.965f, 0.965f, 1f));
        scaleAnim.InsertKeyFrame(1f, System.Numerics.Vector3.One, AppleSheetEase);

        comp.StartAnimation("Opacity", opacityAnim);
        comp.StartAnimation("Offset", offsetAnim);
        comp.StartAnimation("Scale", scaleAnim);
    }

    public static void AnimateModalSheetClose(Visual card, Visual? scrim, Action onCompleted)
    {
        if (scrim is not null)
        {
            var scrimComp = ElementComposition.GetElementVisual(scrim);
            if (scrimComp is not null)
            {
                var sAnim = scrimComp.Compositor.CreateScalarKeyFrameAnimation();
                sAnim.Duration = TimeSpan.FromMilliseconds(160);
                sAnim.InsertKeyFrame(0f, 1f);
                sAnim.InsertKeyFrame(1f, 0f, AppleEaseInOut);
                scrimComp.StartAnimation("Opacity", sAnim);
            }
        }

        var comp = ElementComposition.GetElementVisual(card);
        if (comp is null)
        {
            onCompleted();
            return;
        }

        var compositor = comp.Compositor;
        var opacityAnim = compositor.CreateScalarKeyFrameAnimation();
        opacityAnim.Duration = TimeSpan.FromMilliseconds(160);
        opacityAnim.InsertKeyFrame(0f, 1f);
        opacityAnim.InsertKeyFrame(1f, 0f, AppleEaseInOut);

        var offsetAnim = compositor.CreateVector3KeyFrameAnimation();
        offsetAnim.Duration = TimeSpan.FromMilliseconds(170);
        offsetAnim.InsertKeyFrame(0f, System.Numerics.Vector3.Zero);
        offsetAnim.InsertKeyFrame(1f, new System.Numerics.Vector3(0f, -18f, 0f), AppleEaseInOut);

        comp.StartAnimation("Opacity", opacityAnim);
        comp.StartAnimation("Offset", offsetAnim);

        DispatcherTimer.RunOnce(onCompleted, TimeSpan.FromMilliseconds(175));
    }

    public static void AnimatePopoverOpen(Visual panel)
    {
        var comp = ElementComposition.GetElementVisual(panel);
        if (comp is null) return;

        var compositor = comp.Compositor;
        var bounds = panel.Bounds;
        if (bounds.Width > 0 && bounds.Height > 0)
            comp.CenterPoint = new System.Numerics.Vector3((float)(bounds.Width * 0.85), 0f, 0f);

        var opacityAnim = compositor.CreateScalarKeyFrameAnimation();
        opacityAnim.Duration = TimeSpan.FromMilliseconds(180);
        opacityAnim.InsertKeyFrame(0f, 0f);
        opacityAnim.InsertKeyFrame(1f, 1f, AppleEaseOut);

        var offsetAnim = compositor.CreateVector3KeyFrameAnimation();
        offsetAnim.Duration = TimeSpan.FromMilliseconds(180);
        offsetAnim.InsertKeyFrame(0f, new System.Numerics.Vector3(0f, -8f, 0f));
        offsetAnim.InsertKeyFrame(1f, System.Numerics.Vector3.Zero, AppleEaseOut);

        var scaleAnim = compositor.CreateVector3KeyFrameAnimation();
        scaleAnim.Duration = TimeSpan.FromMilliseconds(180);
        scaleAnim.InsertKeyFrame(0f, new System.Numerics.Vector3(0.955f, 0.955f, 1f));
        scaleAnim.InsertKeyFrame(1f, System.Numerics.Vector3.One, AppleEaseOut);

        comp.StartAnimation("Opacity", opacityAnim);
        comp.StartAnimation("Offset", offsetAnim);
        comp.StartAnimation("Scale", scaleAnim);
    }
}
