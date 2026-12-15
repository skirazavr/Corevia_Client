using System.Buffers.Binary;
using System.IO.Compression;
using System.Security.Cryptography;
using System.Text;

namespace Corevia.Avalonia.Core;

/// <summary>
/// Reader and SHA-256 verifier for Corevia's compressed binary package format (.cvp, CVP1).
/// </summary>
public sealed class CvpArchive
{
    private const ushort FlagDeflate = 1;
    private readonly byte[] _data;
    private readonly ushort _flags;
    private readonly Dictionary<string, CvpEntry> _index;

    private readonly record struct CvpEntry(long Offset, int CompressedLength, int RawLength);

    private CvpArchive(byte[] data, ushort flags, Dictionary<string, CvpEntry> index)
    {
        _data = data;
        _flags = flags;
        _index = index;
    }

    public static CvpArchive? LoadVerified(string baseName, string? expectedSha256 = null)
    {
        var path = ResolvePath(baseName);
        if (path is null || !File.Exists(path))
            return null;

        var data = File.ReadAllBytes(path);
        if (!string.IsNullOrWhiteSpace(expectedSha256))
        {
            var actual = Convert.ToHexStringLower(SHA256.HashData(data));
            var expected = expectedSha256.Trim().ToLowerInvariant();
            if (!CryptographicOperations.FixedTimeEquals(
                Encoding.UTF8.GetBytes(actual),
                Encoding.UTF8.GetBytes(expected)))
            {
                return null;
            }
        }

        return Parse(data);
    }

    private static string? ResolvePath(string baseName)
    {
        var fileName = $"{baseName}.cvp";
        var baseDir = AppContext.BaseDirectory;
        var direct = Path.Combine(baseDir, fileName);
        if (File.Exists(direct))
            return direct;

        var dir = new DirectoryInfo(baseDir);
        for (int i = 0; i < 6 && dir is not null; i++)
        {
            var rel = Path.Combine(dir.FullName, "target", "release", fileName);
            if (File.Exists(rel))
                return rel;
            dir = dir.Parent;
        }
        return null;
    }

    private static CvpArchive? Parse(byte[] data)
    {
        if (data.Length < 10)
            return null;
        if (data[0] != (byte)'C' || data[1] != (byte)'V' || data[2] != (byte)'P' || data[3] != (byte)'1')
            return null;

        var flags = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(4, 2));
        var count = BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(6, 4));
        var cursor = 10;
        var index = new Dictionary<string, CvpEntry>((int)count, StringComparer.Ordinal);

        for (uint i = 0; i < count; i++)
        {
            if (cursor + 2 > data.Length)
                return null;
            var keyLen = BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(cursor, 2));
            cursor += 2;
            if (cursor + keyLen + 16 > data.Length)
                return null;
            var key = Encoding.UTF8.GetString(data, cursor, keyLen);
            cursor += keyLen;

            var offset = (long)BinaryPrimitives.ReadUInt64LittleEndian(data.AsSpan(cursor, 8));
            var compLen = (int)BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(cursor + 8, 4));
            var rawLen = (int)BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(cursor + 12, 4));
            cursor += 16;

            if (offset < 0 || offset + compLen > data.Length)
                return null;

            index[key] = new CvpEntry(offset, compLen, rawLen);
        }

        return new CvpArchive(data, flags, index);
    }

    public byte[]? GetBytes(string key)
    {
        if (!_index.TryGetValue(key, out var entry))
            return null;

        if ((_flags & FlagDeflate) == 0)
        {
            var raw = new byte[entry.CompressedLength];
            Buffer.BlockCopy(_data, (int)entry.Offset, raw, 0, entry.CompressedLength);
            return raw;
        }

        using var input = new MemoryStream(_data, (int)entry.Offset, entry.CompressedLength, writable: false);
        using var deflate = new DeflateStream(input, CompressionMode.Decompress);
        var output = new byte[entry.RawLength];
        var readTotal = 0;
        while (readTotal < output.Length)
        {
            var n = deflate.Read(output, readTotal, output.Length - readTotal);
            if (n == 0) break;
            readTotal += n;
        }
        return output;
    }
}
