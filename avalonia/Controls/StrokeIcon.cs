using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;

namespace Corevia.Avalonia.Controls;

/// <summary>
/// Crisp Lucide-style stroke-only vector icon control.
/// Unlike Avalonia's PathIcon (which fills geometries), StrokeIcon draws open/closed paths
/// strictly as stroked outlines with round caps and joins.
/// </summary>
public sealed class StrokeIcon : Control
{
    public static readonly StyledProperty<string?> DataProperty =
        AvaloniaProperty.Register<StrokeIcon, string?>(nameof(Data));

    public static readonly StyledProperty<IBrush?> ForegroundProperty =
        AvaloniaProperty.Register<StrokeIcon, IBrush?>(nameof(Foreground), Brushes.White);

    public static readonly StyledProperty<double> StrokeThicknessProperty =
        AvaloniaProperty.Register<StrokeIcon, double>(nameof(StrokeThickness), 1.6);

    public static readonly StyledProperty<double> ViewBoxSizeProperty =
        AvaloniaProperty.Register<StrokeIcon, double>(nameof(ViewBoxSize), 24.0);

    private Geometry? _cachedGeometry;
    private string? _cachedData;

    public string? Data
    {
        get => GetValue(DataProperty);
        set => SetValue(DataProperty, value);
    }

    public IBrush? Foreground
    {
        get => GetValue(ForegroundProperty);
        set => SetValue(ForegroundProperty, value);
    }

    public double StrokeThickness
    {
        get => GetValue(StrokeThicknessProperty);
        set => SetValue(StrokeThicknessProperty, value);
    }

    public double ViewBoxSize
    {
        get => GetValue(ViewBoxSizeProperty);
        set => SetValue(ViewBoxSizeProperty, value);
    }

    static StrokeIcon()
    {
        AffectsRender<StrokeIcon>(DataProperty, ForegroundProperty, StrokeThicknessProperty, ViewBoxSizeProperty);
    }

    private Geometry? ResolveGeometry()
    {
        var data = Data;
        if (string.IsNullOrWhiteSpace(data))
            return null;
        if (!ReferenceEquals(data, _cachedData) && data != _cachedData)
        {
            _cachedData = data;
            _cachedGeometry = Geometry.Parse(data);
        }
        return _cachedGeometry;
    }

    public override void Render(DrawingContext context)
    {
        base.Render(context);
        var geometry = ResolveGeometry();
        var foreground = Foreground;
        if (geometry is null || foreground is null)
            return;

        var w = Bounds.Width;
        var h = Bounds.Height;
        if (w <= 0 || h <= 0)
            return;

        var vb = ViewBoxSize > 0 ? ViewBoxSize : 24.0;
        var scale = Math.Min(w, h) / vb;
        if (scale <= 0)
            return;

        var ox = (w - vb * scale) * 0.5;
        var oy = (h - vb * scale) * 0.5;
        var pen = new Pen(
            foreground,
            StrokeThickness / scale,
            lineCap: PenLineCap.Round,
            lineJoin: PenLineJoin.Round);

        using (context.PushTransform(Matrix.CreateScale(scale, scale) * Matrix.CreateTranslation(ox, oy)))
        {
            context.DrawGeometry(null, pen, geometry);
        }
    }
}
