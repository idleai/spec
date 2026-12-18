// Read syntax from the checkout without building or loading runner code.
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using System.Text.Json;

var result = new List<object>();
foreach (var path in args)
{
    var tree = CSharpSyntaxTree.ParseText(File.ReadAllText(path));
    foreach (var contract in tree.GetRoot().DescendantNodes().OfType<InterfaceDeclarationSyntax>())
    {
        if (!contract.Modifiers.Any(SyntaxKind.PublicKeyword)) continue;
        foreach (var member in contract.Members.OfType<MethodDeclarationSyntax>())
        {
            result.Add(new {
                file = path,
                line = member.GetLocation().GetLineSpan().StartLinePosition.Line + 1,
                owner = contract.Identifier.ValueText,
                name = member.Identifier.ValueText,
                result = member.ReturnType.ToString(),
                generic = member.TypeParameterList?.ToString(),
                parameters = member.ParameterList.Parameters.Select(p => new {
                    name = p.Identifier.ValueText,
                    type = p.Type?.ToString(),
                    modifiers = p.Modifiers.ToString(),
                    fallback = p.Default?.Value.ToString()
                })
            });
        }
    }
}
Console.Write(JsonSerializer.Serialize(result));
