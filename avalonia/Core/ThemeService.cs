using System.Buffers.Binary;
using Avalonia;
using Avalonia.Media;
using Avalonia.Styling;

namespace Corevia.Avalonia.Core;

public enum AppThemeMode
{
    Dark,
    Light,
    System
}

/// <summary>
/// Dynamic Dark/Light theme service reading theme.cvp and updating Avalonia brush resources live.
/// </summary>
public sealed class ThemeService
{
    private readonly Dictionary<uint, uint> _darkMap = new();
    private readonly Dictionary<uint, uint> _lightMap = new();

    public AppThemeMode Mode { get; private set; } = AppThemeMode.Dark;
    public bool IsLight { get; private set; }

    public event Action<bool>? ThemeChanged;

    public void Initialize(string? savedMode)
    {
        var archive = CvpArchive.LoadVerified("theme");
        if (archive is not null)
        {
            if (archive.GetBytes("dark") is { } darkBytes)
                ParseRgbTable(darkBytes, _darkMap);
            if (archive.GetBytes("light") is { } lightBytes)
                ParseRgbTable(lightBytes, _lightMap);
        }

        Mode = savedMode?.Trim().ToLowerInvariant() switch
        {
            "light" => AppThemeMode.Light,
            "system" => AppThemeMode.System,
            _ => AppThemeMode.Dark
        };
        Apply();
    }

    private static void ParseRgbTable(byte[] bytes, Dictionary<uint, uint> map)
    {
        map.Clear();
        for (int i = 0; i + 8 <= bytes.Length; i += 8)
        {
            var k = BinaryPrimitives.ReadUInt32LittleEndian(bytes.AsSpan(i, 4));
            var v = BinaryPrimitives.ReadUInt32LittleEndian(bytes.AsSpan(i + 4, 4));
            map[k] = v;
        }
    }

    public void SetMode(AppThemeMode mode)
    {
        Mode = mode;
        Apply();
    }

    public void Apply()
    {
        var app = Application.Current;
        if (app is null) return;

        IsLight = Mode switch
        {
            AppThemeMode.Light => true,
            AppThemeMode.Dark => false,
            AppThemeMode.System => app.ActualThemeVariant == ThemeVariant.Light,
            _ => false
        };

        app.RequestedThemeVariant = IsLight ? ThemeVariant.Light : ThemeVariant.Dark;

        SetBrush(app, "AppBgBrush", MapRgb(0x111315u));
        SetBrush(app, "SidebarBgBrush", MapRgb(0x171A1Du));
        SetBrush(app, "SurfaceBgBrush", MapRgb(0x181B1Fu));
        SetBrush(app, "LoginCardBgBrush", MapRgb(0x1B1D20u));
        SetBrush(app, "CardBgBrush", MapRgb(0x1C1E21u));
        SetBrush(app, "HoverBgBrush", MapRgb(0x23262Au));
        SetBrush(app, "ActivePillBgBrush", MapRgb(0x30231Fu));
        SetBrush(app, "ActivePillBorderBrush", MapRgb(0x76503Fu));
        SetBrush(app, "InputBgBrush", MapRgb(0x1A1D20u));
        SetBrush(app, "InputHoverBgBrush", MapRgb(0x1F2226u));
        SetBrush(app, "InputFocusBgBrush", MapRgb(0x242629u));
        SetBrush(app, "InputBorderBrush", IsLight ? 0x1A000000u : 0x1AFFFFFFu, hasAlpha: true);
        SetBrush(app, "AccentBrush", MapRgb(0xD97757u));
        SetBrush(app, "AccentHoverBrush", MapRgb(0xE48768u));
        SetBrush(app, "AccentTextBrush", MapRgb(0x211815u));
        SetBrush(app, "TextPrimaryBrush", MapRgb(0xF5F2EEu));
        SetBrush(app, "TextSecondaryBrush", MapRgb(0xA8A39Eu));
        SetBrush(app, "TextMutedBrush", MapRgb(0x898D91u));
        SetBrush(app, "BorderSubtleBrush", IsLight ? 0x18000000u : 0x1EFFFFFFu, hasAlpha: true);
        SetBrush(app, "HairlineBrush", IsLight ? 0x14000000u : 0x14FFFFFFu, hasAlpha: true);
        SetBrush(app, "SuccessBrush", 0x8FAF9Au);
        SetBrush(app, "DangerBrush", MapRgb(0xE18B79u));
        SetBrush(app, "InfoBrush", 0x7FA8D1u);

        app.Resources["WindowBackdropBrush"] = BuildBackdropBrush(IsLight);

        ThemeChanged?.Invoke(IsLight);
    }

    private uint MapRgb(uint canonicalHex)
    {
        var map = IsLight ? _lightMap : _darkMap;
        return map.TryGetValue(canonicalHex, out var mapped) ? mapped : canonicalHex;
    }

    private static RadialGradientBrush BuildBackdropBrush(bool isLight)
    {
        var stops = isLight
            ? new[]
            {
                (0.00, 0xFDF4EFu),
                (0.32, 0xFAF3EEu),
                (0.68, 0xF4EAE3u),
                (1.00, 0xEDE0D7u)
            }
            : new[]
            {
                (0.00, 0x261713u),
                (0.30, 0x1C1412u),
                (0.65, 0x151110u),
                (1.00, 0x0F0D0Cu)
            };

        var brush = new RadialGradientBrush
        {
            Center = new RelativePoint(0.5, 0.45, RelativeUnit.Relative),
            GradientOrigin = new RelativePoint(0.5, 0.45, RelativeUnit.Relative),
            RadiusX = new RelativeScalar(0.85, RelativeUnit.Relative),
            RadiusY = new RelativeScalar(0.85, RelativeUnit.Relative)
        };
        foreach (var (offset, hex) in stops)
            brush.GradientStops.Add(new GradientStop(Color.FromRgb((byte)(hex >> 16), (byte)(hex >> 8), (byte)hex), offset));
        return brush;
    }

    private static void SetBrush(Application app, string key, uint hex, bool hasAlpha = false)
    {
        Color c = hasAlpha
            ? Color.FromArgb((byte)(hex >> 24), (byte)(hex >> 16), (byte)(hex >> 8), (byte)hex)
            : Color.FromRgb((byte)(hex >> 16), (byte)(hex >> 8), (byte)hex);
        app.Resources[key] = new SolidColorBrush(c);
    }
}
