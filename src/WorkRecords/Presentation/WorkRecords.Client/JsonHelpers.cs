#nullable enable

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Security.Cryptography;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Threading;
using System.Threading.Tasks;
using WorkRecords.Domains;

namespace WorkRecords.Cli;

internal static partial class Program
{
    private static class JsonHelpers
    {
        public static bool TryGetNonBlankString(JsonObject obj, string key, out string value)
        {
            value = string.Empty;
            if (!obj.TryGetPropertyValue(key, out JsonNode? node) || node is not JsonValue jsonVal)
            {
                return false;
            }

            if (!jsonVal.TryGetValue<string>(out string? str) || string.IsNullOrWhiteSpace(str))
            {
                return false;
            }

            value = str;
            return true;
        }

        public static string GetStringOrDefault(JsonObject obj, string key, string fallback)
        {
            return TryGetNonBlankString(obj, key, out string val) ? val : fallback;
        }

        public static int GetIntOrDefault(JsonObject obj, string key, int fallback)
        {
            if (obj.TryGetPropertyValue(key, out JsonNode? node) &&
                node is JsonValue jsonVal &&
                jsonVal.TryGetValue<int>(out int num))
            {
                return num;
            }

            return fallback;
        }

        public static bool GetBoolOrDefault(JsonObject obj, string key, bool fallback)
        {
            if (obj.TryGetPropertyValue(key, out JsonNode? node) &&
                node is JsonValue jsonVal &&
                jsonVal.TryGetValue<bool>(out bool b))
            {
                return b;
            }

            return fallback;
        }
    }
}
