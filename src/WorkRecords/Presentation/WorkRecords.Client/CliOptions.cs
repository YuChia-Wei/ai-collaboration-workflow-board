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
    private sealed class CliOptions
    {
        private static readonly HashSet<string> ValidCommands = new(StringComparer.Ordinal)
        {
            "context",
            "list",
            "operation",
            "export",
            "submit",
            "mcp"
        };

        public string Command { get; private set; } = string.Empty;
        public string BaseUrl { get; private set; } = "http://127.0.0.1:5180";
        public string? ProductRaw { get; private set; }
        public string Namespace { get; private set; } = "demo";
        public bool NamespaceExplicitlySet { get; private set; }
        public string? WorkflowId { get; private set; }
        public string? OperationId { get; private set; }
        public string? OutFile { get; private set; }
        public string? InputFile { get; private set; }
        public string? OutboxDir { get; private set; }
        public string? ExternalLink { get; private set; }

        public static bool TryParse(string[] args, out CliOptions options, out string? error)
        {
            options = new CliOptions();
            error = null;

            if (args.Length == 0)
            {
                error = "Missing subcommand. Expected one of: context, list, operation, export, submit, mcp.";
                return false;
            }

            string? subcommand = null;
            for (int i = 0; i < args.Length; i++)
            {
                string arg = args[i];
                if (!arg.StartsWith("--", StringComparison.Ordinal))
                {
                    if (subcommand is not null)
                    {
                        error = $"Unexpected positional argument '{arg}'.";
                        return false;
                    }

                    if (!ValidCommands.Contains(arg))
                    {
                        error = $"Unknown subcommand '{arg}'. Expected one of: context, list, operation, export, submit, mcp.";
                        return false;
                    }

                    subcommand = arg;
                    continue;
                }

                string flagName;
                string? flagValue;
                int eqIdx = arg.IndexOf('=');
                if (eqIdx >= 0)
                {
                    flagName = arg[..eqIdx];
                    flagValue = arg[(eqIdx + 1)..];
                }
                else
                {
                    flagName = arg;
                    if (i + 1 >= args.Length)
                    {
                        error = $"Missing value for flag '{flagName}'.";
                        return false;
                    }

                    flagValue = args[++i];
                }

                if (flagName == "--token")
                {
                    error = "Passing tokens on the command line is prohibited; use WORKFLOW_TOKEN environment variable.";
                    return false;
                }

                switch (flagName)
                {
                    case "--base":
                        if (string.IsNullOrWhiteSpace(flagValue))
                        {
                            error = "--base cannot be empty.";
                            return false;
                        }
                        options.BaseUrl = flagValue.Trim();
                        break;

                    case "--product":
                        if (string.IsNullOrWhiteSpace(flagValue))
                        {
                            error = "--product cannot be empty.";
                            return false;
                        }
                        options.ProductRaw = flagValue.Trim();
                        break;

                    case "--namespace":
                        if (string.IsNullOrWhiteSpace(flagValue))
                        {
                            error = "--namespace cannot be empty.";
                            return false;
                        }
                        options.Namespace = flagValue;
                        options.NamespaceExplicitlySet = true;
                        break;

                    case "--workflow":
                        if (string.IsNullOrWhiteSpace(flagValue))
                        {
                            error = "--workflow cannot be empty.";
                            return false;
                        }
                        options.WorkflowId = flagValue;
                        break;

                    case "--operation":
                        if (string.IsNullOrWhiteSpace(flagValue))
                        {
                            error = "--operation cannot be empty.";
                            return false;
                        }
                        options.OperationId = flagValue;
                        break;

                    case "--out":
                        if (string.IsNullOrWhiteSpace(flagValue))
                        {
                            error = "--out cannot be empty.";
                            return false;
                        }
                        options.OutFile = flagValue;
                        break;

                    case "--input":
                        if (string.IsNullOrWhiteSpace(flagValue))
                        {
                            error = "--input cannot be empty.";
                            return false;
                        }
                        options.InputFile = flagValue;
                        break;

                    case "--outbox":
                        if (string.IsNullOrWhiteSpace(flagValue))
                        {
                            error = "--outbox cannot be empty.";
                            return false;
                        }
                        options.OutboxDir = flagValue;
                        break;

                    case "--external-link":
                        options.ExternalLink = flagValue;
                        break;

                    default:
                        error = $"Unknown flag '{flagName}'.";
                        return false;
                }
            }

            if (subcommand is null)
            {
                error = "Missing subcommand. Expected one of: context, list, operation, export, submit, mcp.";
                return false;
            }

            options.Command = subcommand;
            return true;
        }
    }
}
