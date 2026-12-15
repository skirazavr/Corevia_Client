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

        SetBrush(app, "AppBgBrush", IsLight ? 0xF5F1ECu : 0x111315u);
        SetBrush(app, "SidebarBgBrush", IsLight ? 0xEFEAE3u : 0x181716u);
        SetBrush(app, "SurfaceBgBrush", IsLight ? 0xFAF7F2u : 0x181A1Du);
        SetBrush(app, "CardBgBrush", IsLight ? 0xFFFFFFu : 0x1C1E21u);
        SetBrush(app, "HoverBgBrush", IsLight ? 0xE7E0D7u : 0x232120u);
        SetBrush(app, "ActivePillBgBrush", IsLight ? 0xF1DED5u : 0x30231Fu);
        SetBrush(app, "AccentBrush", 0xD97757u);
        SetBrush(app, "AccentHoverBrush", 0xE48768u);
        SetBrush(app, "AccentTextBrush", 0x211815u);
        SetBrush(app, "TextPrimaryBrush", IsLight ? 0x1E1B18u : 0xF5F2EEu);
        SetBrush(app, "TextSecondaryBrush", IsLight ? 0x5B554Fu : 0xA8A39Eu);
        SetBrush(app, "TextMutedBrush", IsLight ? 0x857D75u : 0x898D91u);
        SetBrush(app, "BorderSubtleBrush", IsLight ? 0x18000000u : 0x18FFFFFFu, hasAlpha: true);
        SetBrush(app, "HairlineBrush", IsLight ? 0x14000000u : 0x14FFFFFFu, hasAlpha: true);
        SetBrush(app, "SuccessBrush", 0x8FAF9Au);
        SetBrush(app, "DangerBrush", 0xE18B79u);
        SetBrush(app, "InfoBrush", 0x7FA8D1u);

        ThemeChanged?.Invoke(IsLight);
    }

    private static void SetBrush(Application app, string key, uint hex, bool hasAlpha = false)
    {
        Color c = hasAlpha
            ? Color.FromArgb((byte)(hex >> 24), (byte)(hex >> 16), (byte)(hex >> 8), (byte)hex)
            : Color.FromRgb((byte)(hex >> 16), (byte)(hex >> 8), (byte)hex);
        app.Resources[key] = new SolidColorBrush(c);
    }
}
