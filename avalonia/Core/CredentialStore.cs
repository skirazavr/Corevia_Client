using System.Security.Cryptography;
using System.Text;
using System.Text.Json;

namespace Corevia.Avalonia.Core;

public sealed record SavedCredentials(string Username, string Password);

/// <summary>
/// Encrypts and stores remembered login credentials using Windows DPAPI (ProtectedData).
/// </summary>
public static class CredentialStore
{
    private static readonly byte[] Entropy = Encoding.UTF8.GetBytes("Corevia.Avalonia.DPAPI.v1");

    private static string CredentialsPath()
    {
        var appData = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
        var dir = Path.Combine(appData, "Corevia");
        Directory.CreateDirectory(dir);
        return Path.Combine(dir, "credentials.dpapi");
    }

    public static void Save(string username, string password)
    {
        try
        {
            var json = JsonSerializer.Serialize(new SavedCredentials(username, password));
            var plain = Encoding.UTF8.GetBytes(json);
            var cipher = ProtectedData.Protect(plain, Entropy, DataProtectionScope.CurrentUser);
            File.WriteAllBytes(CredentialsPath(), cipher);
        }
        catch
        {
            // Ignore non-fatal DPAPI write errors.
        }
    }

    public static SavedCredentials? Load()
    {
        try
        {
            var path = CredentialsPath();
            if (!File.Exists(path)) return null;
            var cipher = File.ReadAllBytes(path);
            var plain = ProtectedData.Unprotect(cipher, Entropy, DataProtectionScope.CurrentUser);
            var json = Encoding.UTF8.GetString(plain);
            return JsonSerializer.Deserialize<SavedCredentials>(json);
        }
        catch
        {
            return null;
        }
    }

    public static void Clear()
    {
        try
        {
            var path = CredentialsPath();
            if (File.Exists(path))
                File.Delete(path);
        }
        catch
        {
            // Ignore.
        }
    }
}
