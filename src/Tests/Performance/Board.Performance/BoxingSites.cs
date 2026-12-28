using System.Reflection;
using System.Reflection.Emit;

namespace Board.Performance;

// Inspect instructions, never raw byte matches. Tokens and branch operands can contain the same bytes.
internal static class BoxingSites
{
    private static readonly Dictionary<short, OpCode> Codes = typeof(OpCodes)
        .GetFields(BindingFlags.Public | BindingFlags.Static)
        .Select(field => (OpCode)field.GetValue(null)!).ToDictionary(op => op.Value);

    internal static object Inspect()
    {
        var control = typeof(AllocationChecks);
        var box = control.GetMethod(nameof(AllocationChecks.Box), BindingFlags.Static | BindingFlags.NonPublic)!;
        var unbox = control.GetMethod(nameof(AllocationChecks.Unbox), BindingFlags.Static | BindingFlags.NonPublic)!;
        if (!Read(box).Any(site => site.Op == OpCodes.Box) || !Read(unbox).Any(site => site.Op == OpCodes.Unbox_Any))
            throw new InvalidDataException("IL controls not detected");

        string[] assemblies = ["ProductPlanning.Domains", "ProductPlanning.Sqlite", "WorkRecords.Sqlite",
            "WorkflowBoard.Composition", "WorkflowCollaboration.Sqlite", "ExternalSources.Sqlite"];
        return assemblies.Select(name =>
        {
            const BindingFlags flags = BindingFlags.DeclaredOnly | BindingFlags.Instance | BindingFlags.Static
                | BindingFlags.Public | BindingFlags.NonPublic;
            var methods = Assembly.Load(name).GetTypes()
                .SelectMany(type => type.GetMethods(flags).Cast<MethodBase>().Concat(type.GetConstructors(flags)))
                .Where(method => method.GetMethodBody() != null).ToArray();
            if (methods.Length == 0) throw new InvalidDataException("No IL bodies in " + name);
            var sites = from method in methods
                        from site in Read(method)
                        select $"{method.DeclaringType!.FullName}.{method.Name} IL_{site.Offset:x4} {site.Op.Name} {site.Type}";
            return new { assembly = name, methods = methods.Length, sites = sites.ToArray() };
        }).ToArray();
    }

    private static IEnumerable<(int Offset, OpCode Op, Type Type)> Read(MethodBase method)
    {
        var il = method.GetMethodBody()!.GetILAsByteArray()!;
        var i = 0;
        while (i < il.Length)
        {
            var offset = i;
            var first = il[i++];
            var op = Codes[first == 0xfe ? unchecked((short)(0xfe00 | il[i++])) : first];
            if (op == OpCodes.Box || op == OpCodes.Unbox || op == OpCodes.Unbox_Any)
            {
                var type = method.Module.ResolveType(BitConverter.ToInt32(il, i),
                    method.DeclaringType!.GetGenericArguments(), method.IsGenericMethod ? method.GetGenericArguments() : null);
                yield return (offset, op, type);
            }
            i += op.OperandType switch
            {
                OperandType.InlineNone => 0,
                OperandType.ShortInlineBrTarget or OperandType.ShortInlineI or OperandType.ShortInlineVar => 1,
                OperandType.InlineVar => 2,
                OperandType.InlineI8 or OperandType.InlineR => 8,
                OperandType.InlineSwitch => 4 + 4 * BitConverter.ToInt32(il, i),
                _ => 4
            };
        }
        if (i != il.Length) throw new InvalidDataException("Incomplete IL for " + method);
    }
}
