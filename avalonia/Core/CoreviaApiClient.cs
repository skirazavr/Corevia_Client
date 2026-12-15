using System.Net;
using System.Net.Http.Headers;
using System.Net.Http.Json;
using System.Text.Json;

namespace Corevia.Avalonia.Core;

public sealed class MfaRequiredException : Exception;

public sealed class LoginLockedException(int? retryAfterSecs) : Exception
{
    public int? RetryAfterSecs { get; } = retryAfterSecs;
}

/// <summary>
/// Stateful HTTP/cookie/CSRF API client matching Corevia Backend (/api/**).
/// </summary>
public sealed class CoreviaApiClient
{
    private readonly CookieContainer _cookies = new();
    private HttpClient _http;
    private string _baseUrl;

    private static readonly JsonSerializerOptions JsonOpts = new()
    {
        PropertyNameCaseInsensitive = true,
        Converters = { new FlexibleStringConverter() }
    };

    public CoreviaApiClient(string baseUrl)
    {
        _baseUrl = baseUrl.TrimEnd('/');
        _http = BuildClient(_cookies);
    }

    public string BaseUrl => _baseUrl;

    public void SetBaseUrl(string url)
    {
        _baseUrl = url.Trim().TrimEnd('/');
    }

    private static HttpClient BuildClient(CookieContainer cookies)
    {
        var handler = new HttpClientHandler
        {
            CookieContainer = cookies,
            UseCookies = true,
            AutomaticDecompression = DecompressionMethods.GZip | DecompressionMethods.Deflate
        };
        return new HttpClient(handler)
        {
            Timeout = TimeSpan.FromSeconds(15)
        };
    }

    private async Task<(string HeaderName, string Token)> FetchCsrfAsync(CancellationToken ct = default)
    {
        using var req = new HttpRequestMessage(HttpMethod.Get, $"{_baseUrl}/api/auth/csrf");
        req.Headers.Accept.Add(new MediaTypeWithQualityHeaderValue("application/json"));
        using var resp = await _http.SendAsync(req, ct);
        resp.EnsureSuccessStatusCode();
        var doc = await resp.Content.ReadFromJsonAsync<JsonElement>(JsonOpts, ct);
        var headerName = doc.GetProperty("headerName").GetString() ?? "X-XSRF-TOKEN";
        var token = doc.GetProperty("token").GetString() ?? string.Empty;
        return (headerName, token);
    }

    public async Task<SessionInfo> LoginAsync(string username, string password, string? totpCode = null, CancellationToken ct = default)
    {
        var (headerName, token) = await FetchCsrfAsync(ct);
        using var req = new HttpRequestMessage(HttpMethod.Post, $"{_baseUrl}/api/auth/login");
        req.Headers.Accept.Add(new MediaTypeWithQualityHeaderValue("application/json"));
        req.Headers.TryAddWithoutValidation(headerName, token);
        req.Content = JsonContent.Create(new
        {
            username = username.Trim(),
            password,
            totpCode = string.IsNullOrWhiteSpace(totpCode) ? null : totpCode.Trim()
        });

        using var resp = await _http.SendAsync(req, ct);
        if (resp.StatusCode == HttpStatusCode.Unauthorized)
        {
            var body = await resp.Content.ReadAsStringAsync(ct);
            try
            {
                var errDoc = JsonSerializer.Deserialize<JsonElement>(body, JsonOpts);
                if (errDoc.TryGetProperty("mfaRequired", out var mfa) && mfa.GetBoolean())
                    throw new MfaRequiredException();
            }
            catch (JsonException)
            {
            }
            throw new InvalidOperationException("INVALID_CREDENTIALS");
        }

        if (resp.StatusCode == HttpStatusCode.TooManyRequests)
        {
            int? secs = null;
            if (resp.Headers.TryGetValues("Retry-After", out var vals)
                && int.TryParse(vals.FirstOrDefault(), out var parsed)
                && parsed > 0)
            {
                secs = parsed;
            }
            throw new LoginLockedException(secs);
        }

        resp.EnsureSuccessStatusCode();
        var session = await resp.Content.ReadFromJsonAsync<SessionInfo>(JsonOpts, ct);
        return session ?? throw new InvalidOperationException("EMPTY_SESSION");
    }

    public async Task LogoutAsync(CancellationToken ct = default)
    {
        try
        {
            var (headerName, token) = await FetchCsrfAsync(ct);
            using var req = new HttpRequestMessage(HttpMethod.Post, $"{_baseUrl}/api/auth/logout");
            req.Headers.TryAddWithoutValidation(headerName, token);
            using var _ = await _http.SendAsync(req, ct);
        }
        catch
        {
            // Clear local session regardless.
        }
        _http.Dispose();
        _http = BuildClient(new CookieContainer());
    }

    public async Task<string> GetServerVersionAsync(CancellationToken ct = default)
    {
        using var resp = await _http.GetAsync($"{_baseUrl}/api/version", ct);
        resp.EnsureSuccessStatusCode();
        var text = (await resp.Content.ReadAsStringAsync(ct)).Trim();
        if (text.StartsWith('{'))
        {
            var doc = JsonSerializer.Deserialize<JsonElement>(text, JsonOpts);
            if (doc.TryGetProperty("version", out var v))
                return v.GetString() ?? text;
        }
        return text.Trim('"');
    }

    public async Task<TaskBoardDto> GetTaskBoardAsync(CancellationToken ct = default)
    {
        var res = await _http.GetFromJsonAsync<TaskBoardDto>($"{_baseUrl}/api/tasks/board", JsonOpts, ct);
        return res ?? new TaskBoardDto();
    }

    public async Task<PageResult<OrderSummary>> GetOrdersPageAsync(int page = 1, int size = 20, CancellationToken ct = default)
    {
        var res = await _http.GetFromJsonAsync<PageResult<OrderSummary>>($"{_baseUrl}/api/orders/page?page={page}&size={size}", JsonOpts, ct);
        return res ?? new PageResult<OrderSummary>();
    }

    public async Task<PageResult<DebtorSummary>> GetDebtorsPageAsync(int page = 1, int size = 20, CancellationToken ct = default)
    {
        var res = await _http.GetFromJsonAsync<PageResult<DebtorSummary>>($"{_baseUrl}/api/payments/debtors/page?page={page}&size={size}", JsonOpts, ct);
        return res ?? new PageResult<DebtorSummary>();
    }

    public async Task<PageResult<NotificationEntry>> GetNotificationsPageAsync(int page = 1, int size = 12, CancellationToken ct = default)
    {
        var res = await _http.GetFromJsonAsync<PageResult<NotificationEntry>>($"{_baseUrl}/api/notifications?page={page}&size={size}", JsonOpts, ct);
        return res ?? new PageResult<NotificationEntry>();
    }
}
