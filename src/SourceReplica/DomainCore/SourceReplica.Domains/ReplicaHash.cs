using System.Globalization;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace SourceReplica.Domains;

public static class ReplicaHash
{
    private const long MaxSafeInteger = 9_007_199_254_740_991L;

    public static string Bytes(byte[] value)
    {
        ArgumentNullException.ThrowIfNull(value);
        var digest = SHA256.HashData(value);
        return "sha256:" + Convert.ToHexString(digest).ToLowerInvariant();
    }

    public static string Canonical(JsonNode? value)
    {
        var sb = new StringBuilder();
        WriteNode(sb, value);
        return sb.ToString();
    }

    public static string Digest(JsonNode? value)
    {
        var canonical = Canonical(value);
        return Bytes(Encoding.UTF8.GetBytes(canonical));
    }

    private static void WriteNode(StringBuilder sb, JsonNode? node)
    {
        switch (node)
        {
            case null:
                sb.Append("null");
                return;
            case JsonObject obj:
                WriteObject(sb, obj);
                return;
            case JsonArray arr:
                WriteArray(sb, arr);
                return;
            case JsonValue val:
                WriteValue(sb, val);
                return;
            default:
                throw new ReplicaFault("invalid_canonical_value", 400);
        }
    }

    private static void WriteObject(StringBuilder sb, JsonObject obj)
    {
        sb.Append('{');
        var entries = obj.OrderBy(static kv => kv.Key, StringComparer.Ordinal);
        var first = true;
        foreach (var (key, val) in entries)
        {
            if (!first)
            {
                sb.Append(',');
            }

            first = false;
            WriteEscapedString(sb, key);
            sb.Append(':');
            WriteNode(sb, val);
        }

        sb.Append('}');
    }

    private static void WriteArray(StringBuilder sb, JsonArray arr)
    {
        sb.Append('[');
        for (var i = 0; i < arr.Count; i++)
        {
            if (i > 0)
            {
                sb.Append(',');
            }

            WriteNode(sb, arr[i]);
        }

        sb.Append(']');
    }

    private static void WriteValue(StringBuilder sb, JsonValue val)
    {
        if (val.TryGetValue<JsonElement>(out var elem))
        {
            WriteJsonElement(sb, elem);
            return;
        }

        if (val.TryGetValue<bool>(out var b))
        {
            sb.Append(b ? "true" : "false");
            return;
        }

        if (val.TryGetValue<string>(out var s))
        {
            if (s is null)
            {
                sb.Append("null");
            }
            else
            {
                WriteEscapedString(sb, s);
            }

            return;
        }

        if (val.TryGetValue<byte>(out var u8))
        {
            sb.Append(u8.ToString(CultureInfo.InvariantCulture));
            return;
        }

        if (val.TryGetValue<sbyte>(out var i8))
        {
            sb.Append(i8.ToString(CultureInfo.InvariantCulture));
            return;
        }

        if (val.TryGetValue<short>(out var i16))
        {
            sb.Append(i16.ToString(CultureInfo.InvariantCulture));
            return;
        }

        if (val.TryGetValue<ushort>(out var u16))
        {
            sb.Append(u16.ToString(CultureInfo.InvariantCulture));
            return;
        }

        if (val.TryGetValue<int>(out var i32))
        {
            sb.Append(i32.ToString(CultureInfo.InvariantCulture));
            return;
        }

        if (val.TryGetValue<uint>(out var u32))
        {
            sb.Append(u32.ToString(CultureInfo.InvariantCulture));
            return;
        }

        if (val.TryGetValue<long>(out var i64))
        {
            WriteSafeLong(sb, i64);
            return;
        }

        if (val.TryGetValue<ulong>(out var u64))
        {
            if (u64 > (ulong)MaxSafeInteger)
            {
                throw new ReplicaFault("invalid_canonical_number", 400);
            }

            sb.Append(u64.ToString(CultureInfo.InvariantCulture));
            return;
        }

        if (val.TryGetValue<double>(out var dbl))
        {
            WriteSafeDouble(sb, dbl);
            return;
        }

        if (val.TryGetValue<float>(out var flt))
        {
            WriteSafeDouble(sb, flt);
            return;
        }

        if (val.TryGetValue<decimal>(out var dec))
        {
            if (dec == 0m)
            {
                var isNegativeZero = (decimal.GetBits(dec)[3] & unchecked((int)0x80000000)) != 0;
                if (isNegativeZero)
                {
                    throw new ReplicaFault("invalid_canonical_number", 400);
                }

                sb.Append('0');
                return;
            }

            if (decimal.Truncate(dec) != dec || Math.Abs(dec) > MaxSafeInteger)
            {
                throw new ReplicaFault("invalid_canonical_number", 400);
            }

            sb.Append(((long)dec).ToString(CultureInfo.InvariantCulture));
            return;
        }

        throw new ReplicaFault("invalid_canonical_value", 400);
    }

    private static void WriteJsonElement(StringBuilder sb, JsonElement elem)
    {
        switch (elem.ValueKind)
        {
            case JsonValueKind.Null:
                sb.Append("null");
                return;
            case JsonValueKind.True:
                sb.Append("true");
                return;
            case JsonValueKind.False:
                sb.Append("false");
                return;
            case JsonValueKind.String:
                WriteEscapedString(sb, elem.GetString()!);
                return;
            case JsonValueKind.Number:
            {
                var raw = elem.GetRawText();
                if (elem.TryGetInt64(out var l))
                {
                    if (l == 0 && raw.StartsWith('-'))
                    {
                        throw new ReplicaFault("invalid_canonical_number", 400);
                    }

                    WriteSafeLong(sb, l);
                    return;
                }

                if (elem.TryGetDouble(out var d))
                {
                    if (d == 0.0 && raw.StartsWith('-'))
                    {
                        throw new ReplicaFault("invalid_canonical_number", 400);
                    }

                    WriteSafeDouble(sb, d);
                    return;
                }

                throw new ReplicaFault("invalid_canonical_number", 400);
            }
            case JsonValueKind.Array:
            {
                sb.Append('[');
                var first = true;
                foreach (var item in elem.EnumerateArray())
                {
                    if (!first)
                    {
                        sb.Append(',');
                    }

                    first = false;
                    WriteJsonElement(sb, item);
                }

                sb.Append(']');
                return;
            }
            case JsonValueKind.Object:
            {
                sb.Append('{');
                var props = elem.EnumerateObject().OrderBy(static p => p.Name, StringComparer.Ordinal);
                var first = true;
                foreach (var prop in props)
                {
                    if (!first)
                    {
                        sb.Append(',');
                    }

                    first = false;
                    WriteEscapedString(sb, prop.Name);
                    sb.Append(':');
                    WriteJsonElement(sb, prop.Value);
                }

                sb.Append('}');
                return;
            }
            default:
                throw new ReplicaFault("invalid_canonical_value", 400);
        }
    }

    private static void WriteSafeLong(StringBuilder sb, long value)
    {
        if (value < -MaxSafeInteger || value > MaxSafeInteger)
        {
            throw new ReplicaFault("invalid_canonical_number", 400);
        }

        sb.Append(value.ToString(CultureInfo.InvariantCulture));
    }

    private static void WriteSafeDouble(StringBuilder sb, double value)
    {
        if (!double.IsFinite(value))
        {
            throw new ReplicaFault("invalid_canonical_number", 400);
        }

        if (value == 0.0)
        {
            if (double.IsNegative(value))
            {
                throw new ReplicaFault("invalid_canonical_number", 400);
            }

            sb.Append('0');
            return;
        }

        if (Math.Truncate(value) != value || Math.Abs(value) > MaxSafeInteger)
        {
            throw new ReplicaFault("invalid_canonical_number", 400);
        }

        sb.Append(((long)value).ToString(CultureInfo.InvariantCulture));
    }

    private static void WriteEscapedString(StringBuilder sb, string value)
    {
        sb.Append('"');
        for (var i = 0; i < value.Length; i++)
        {
            var c = value[i];
            switch (c)
            {
                case '"':
                    sb.Append("\\\"");
                    break;
                case '\\':
                    sb.Append("\\\\");
                    break;
                case '\b':
                    sb.Append("\\b");
                    break;
                case '\f':
                    sb.Append("\\f");
                    break;
                case '\n':
                    sb.Append("\\n");
                    break;
                case '\r':
                    sb.Append("\\r");
                    break;
                case '\t':
                    sb.Append("\\t");
                    break;
                default:
                    if (c < 0x20)
                    {
                        sb.Append("\\u");
                        sb.Append(((int)c).ToString("x4", CultureInfo.InvariantCulture));
                    }
                    else if (char.IsHighSurrogate(c))
                    {
                        if (i + 1 < value.Length && char.IsLowSurrogate(value[i + 1]))
                        {
                            sb.Append(c);
                            sb.Append(value[i + 1]);
                            i++;
                        }
                        else
                        {
                            sb.Append("\\u");
                            sb.Append(((int)c).ToString("x4", CultureInfo.InvariantCulture));
                        }
                    }
                    else if (char.IsLowSurrogate(c))
                    {
                        sb.Append("\\u");
                        sb.Append(((int)c).ToString("x4", CultureInfo.InvariantCulture));
                    }
                    else
                    {
                        sb.Append(c);
                    }

                    break;
            }
        }

        sb.Append('"');
    }
}
