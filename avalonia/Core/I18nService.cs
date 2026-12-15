using System.Buffers.Binary;
using System.Text;

namespace Corevia.Avalonia.Core;

public enum AppLanguage
{
    En,
    Ru,
    Be
}

/// <summary>
/// Runtime localization service backed by i18n.cvp (EN / RU / BE).
/// </summary>
public sealed class I18nService
{
    private readonly Dictionary<string, (string En, string Ru, string Be)> _table = new(StringComparer.Ordinal);
    public AppLanguage Current { get; private set; } = AppLanguage.Ru;
    public bool LoadedFromCvp { get; private set; }

    public event Action? LanguageChanged;

    public void Initialize(AppLanguage initial)
    {
        Current = initial;
        var archive = CvpArchive.LoadVerified("i18n");
        var bytes = archive?.GetBytes("i18n_table");
        if (bytes is not null && ParseTable(bytes))
        {
            LoadedFromCvp = true;
        }
    }

    private bool ParseTable(byte[] bytes)
    {
        if (bytes.Length < 4)
            return false;
        var count = BinaryPrimitives.ReadUInt32LittleEndian(bytes.AsSpan(0, 4));
        var cursor = 4;
        _table.Clear();
        for (uint i = 0; i < count; i++)
        {
            var k = ReadStr(bytes, ref cursor);
            var en = ReadStr(bytes, ref cursor);
            var ru = ReadStr(bytes, ref cursor);
            var be = ReadStr(bytes, ref cursor);
            if (k is null || en is null || ru is null || be is null)
                return false;
            _table[k] = (en, ru, be);
        }
        return _table.Count > 0;
    }

    private static string? ReadStr(byte[] buf, ref int cursor)
    {
        if (cursor + 2 > buf.Length)
            return null;
        var len = BinaryPrimitives.ReadUInt16LittleEndian(buf.AsSpan(cursor, 2));
        cursor += 2;
        if (cursor + len > buf.Length)
            return null;
        var s = Encoding.UTF8.GetString(buf, cursor, len);
        cursor += len;
        return s;
    }

    public void SetLanguage(AppLanguage lang)
    {
        if (Current == lang) return;
        Current = lang;
        LanguageChanged?.Invoke();
    }

    public static AppLanguage ParseLanguage(string? code) => code?.Trim().ToLowerInvariant() switch
    {
        "ru" or "rus" or "russian" => AppLanguage.Ru,
        "be" or "by" or "bel" or "belarusian" => AppLanguage.Be,
        _ => AppLanguage.En
    };

    public static string ToCode(AppLanguage lang) => lang switch
    {
        AppLanguage.Ru => "ru",
        AppLanguage.Be => "be",
        _ => "en"
    };

    public string T(string key)
    {
        if (_table.TryGetValue(key, out var entry))
        {
            return Current switch
            {
                AppLanguage.Ru => entry.Ru,
                AppLanguage.Be => entry.Be,
                _ => entry.En
            };
        }
        return key;
    }

    public string Tf(string key, params object[] args)
    {
        var template = T(key);
        for (int i = 0; i < args.Length; i++)
        {
            template = template.Replace("{}", args[i]?.ToString() ?? string.Empty);
        }
        return template;
    }
}
