using System.Text.Json;
using System.Text.Json.Serialization;

namespace Corevia.Avalonia.Core;

public sealed class AppSettings
{
    [JsonPropertyName("themeMode")]
    public string ThemeMode { get; set; } = "dark";

    [JsonPropertyName("language")]
    public string Language { get; set; } = "ru";

    [JsonPropertyName("serverUrl")]
    public string ServerUrl { get; set; } = "http://localhost:8080";

    [JsonPropertyName("soundEnabled")]
    public bool SoundEnabled { get; set; } = true;

    [JsonPropertyName("helpHints")]
    public Dictionary<string, bool> HelpHints { get; set; } = new();

    private static readonly JsonSerializerOptions JsonOpts = new()
    {
        WriteIndented = true,
        PropertyNameCaseInsensitive = true
    };

    public static string ResolveSettingsPath()
    {
        var portable = Path.Combine(AppContext.BaseDirectory, "settings.json");
        try
        {
            var probe = Path.Combine(AppContext.BaseDirectory, ".corevia_write_probe");
            File.WriteAllBytes(probe, []);
            File.Delete(probe);
            return portable;
        }
        catch
        {
            var appData = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
            var dir = Path.Combine(appData, "Corevia");
            Directory.CreateDirectory(dir);
            return Path.Combine(dir, "settings.json");
        }
    }

    public static AppSettings LoadOrCreate()
    {
        var path = ResolveSettingsPath();
        if (File.Exists(path))
        {
            try
            {
                var json = File.ReadAllText(path);
                var parsed = JsonSerializer.Deserialize<AppSettings>(json, JsonOpts);
                if (parsed is not null)
                    return parsed;
            }
            catch
            {
                // Fall back to defaults on corrupt settings file.
            }
        }
        var fresh = new AppSettings();
        fresh.Save();
        return fresh;
    }

    public void Save()
    {
        try
        {
            var path = ResolveSettingsPath();
            var dir = Path.GetDirectoryName(path);
            if (!string.IsNullOrEmpty(dir))
                Directory.CreateDirectory(dir);
            File.WriteAllText(path, JsonSerializer.Serialize(this, JsonOpts) + Environment.NewLine);
        }
        catch
        {
            // Ignore non-fatal settings write errors.
        }
    }

    public string ResolvedServerUrl()
    {
        var envUrl = Environment.GetEnvironmentVariable("COREVIA_API_URL");
        if (!string.IsNullOrWhiteSpace(envUrl))
            return envUrl.Trim().TrimEnd('/');
        if (!string.IsNullOrWhiteSpace(ServerUrl))
            return ServerUrl.Trim().TrimEnd('/');
        return "http://localhost:8080";
    }
}
