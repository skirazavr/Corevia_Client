using System.Globalization;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Corevia.Avalonia.Core;

/// <summary>
/// Deserializes either JSON strings or numbers (e.g. numeric database IDs) into strings.
/// </summary>
public sealed class FlexibleStringConverter : JsonConverter<string>
{
    public override string Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
    {
        return reader.TokenType switch
        {
            JsonTokenType.String => reader.GetString() ?? string.Empty,
            JsonTokenType.Number => reader.TryGetInt64(out var l)
                ? l.ToString(CultureInfo.InvariantCulture)
                : reader.GetDouble().ToString(CultureInfo.InvariantCulture),
            JsonTokenType.True => "true",
            JsonTokenType.False => "false",
            JsonTokenType.Null => string.Empty,
            _ => SkipAndReturnEmpty(ref reader)
        };
    }

    private static string SkipAndReturnEmpty(ref Utf8JsonReader reader)
    {
        reader.Skip();
        return string.Empty;
    }

    public override void Write(Utf8JsonWriter writer, string value, JsonSerializerOptions options)
        => writer.WriteStringValue(value);
}

public sealed class SessionInfo
{
    [JsonPropertyName("id")]
    [JsonConverter(typeof(FlexibleStringConverter))]
    public string Id { get; set; } = string.Empty;

    [JsonPropertyName("username")]
    public string Username { get; set; } = string.Empty;

    [JsonPropertyName("displayName")]
    public string DisplayName { get; set; } = string.Empty;

    [JsonPropertyName("firstName")]
    public string FirstName { get; set; } = string.Empty;

    [JsonPropertyName("lastName")]
    public string LastName { get; set; } = string.Empty;

    [JsonPropertyName("role")]
    public string Role { get; set; } = "USER";

    [JsonPropertyName("hasAvatar")]
    public bool HasAvatar { get; set; }

    [JsonPropertyName("canViewFinance")]
    public bool CanViewFinance { get; set; }

    [JsonPropertyName("canAdminister")]
    public bool CanAdminister { get; set; }

    [JsonPropertyName("protectedUser")]
    public bool ProtectedUser { get; set; }

    public bool ResolvedCanViewFinance =>
        CanViewFinance
        || string.Equals(Role, "ADMIN", StringComparison.OrdinalIgnoreCase)
        || string.Equals(Role, "MANAGER", StringComparison.OrdinalIgnoreCase);

    public bool ResolvedCanAdminister =>
        CanAdminister
        || string.Equals(Role, "ADMIN", StringComparison.OrdinalIgnoreCase);

    public string ResolvedDisplayName =>
        !string.IsNullOrWhiteSpace(DisplayName)
            ? DisplayName
            : $"{FirstName} {LastName}".Trim() is { Length: > 0 } full
                ? full
                : Username;
}

public sealed class TaskItem
{
    [JsonPropertyName("id")]
    [JsonConverter(typeof(FlexibleStringConverter))]
    public string Id { get; set; } = string.Empty;

    [JsonPropertyName("title")]
    public string Title { get; set; } = string.Empty;

    [JsonPropertyName("status")]
    public string Status { get; set; } = string.Empty;

    [JsonPropertyName("priority")]
    public string Priority { get; set; } = "NORMAL";

    [JsonPropertyName("dueDate")]
    public string? DueDate { get; set; }

    [JsonPropertyName("orderNumber")]
    public string? OrderNumber { get; set; }

    [JsonPropertyName("clientName")]
    public string? ClientName { get; set; }
}

public sealed class TaskBoardDto
{
    [JsonPropertyName("active")]
    public List<TaskItem> Active { get; set; } = [];

    [JsonPropertyName("upcoming")]
    public List<TaskItem> Upcoming { get; set; } = [];

    [JsonPropertyName("overdue")]
    public List<TaskItem> Overdue { get; set; } = [];
}

public sealed class OrderSummary
{
    [JsonPropertyName("id")]
    [JsonConverter(typeof(FlexibleStringConverter))]
    public string Id { get; set; } = string.Empty;

    [JsonPropertyName("orderNumber")]
    public string OrderNumber { get; set; } = string.Empty;

    [JsonPropertyName("clientName")]
    public string ClientName { get; set; } = string.Empty;

    [JsonPropertyName("status")]
    public string Status { get; set; } = string.Empty;

    [JsonPropertyName("totalAmount")]
    public double TotalAmount { get; set; }

    [JsonPropertyName("closed")]
    public bool Closed { get; set; }

    [JsonPropertyName("createdAt")]
    public string? CreatedAt { get; set; }
}

public sealed class DebtorSummary
{
    [JsonPropertyName("invoiceId")]
    [JsonConverter(typeof(FlexibleStringConverter))]
    public string InvoiceId { get; set; } = string.Empty;

    [JsonPropertyName("clientName")]
    public string ClientName { get; set; } = string.Empty;

    [JsonPropertyName("invoiceNumber")]
    public string InvoiceNumber { get; set; } = string.Empty;

    [JsonPropertyName("outstandingAmount")]
    public double OutstandingAmount { get; set; }
}

public sealed class NotificationEntry
{
    [JsonPropertyName("id")]
    [JsonConverter(typeof(FlexibleStringConverter))]
    public string Id { get; set; } = string.Empty;

    [JsonPropertyName("title")]
    public string Title { get; set; } = string.Empty;

    [JsonPropertyName("message")]
    public string Message { get; set; } = string.Empty;

    [JsonPropertyName("read")]
    public bool Read { get; set; }

    [JsonPropertyName("createdAt")]
    public string CreatedAt { get; set; } = string.Empty;
}

public sealed class PageResult<T>
{
    [JsonPropertyName("content")]
    public List<T> Content { get; set; } = [];

    [JsonPropertyName("totalElements")]
    public long TotalElements { get; set; }

    [JsonPropertyName("totalPages")]
    public int TotalPages { get; set; }
}
