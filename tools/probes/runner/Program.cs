using System.Reflection;
using System.Text.Json;

// Resolve the worker's dependencies beside the pinned assembly at runtime.
var worker = Assembly.LoadFrom(args[0]);
var parser = worker.GetType("GitHub.Runner.Worker.EnvFileKeyValuePairs", throwOnError: true);
foreach (var path in args.Skip(1))
{
    // The runner only uses its context to log a missing file.
    var pairs = (IEnumerable<KeyValuePair<string, string>>)Activator.CreateInstance(parser, null, path);
    Console.WriteLine(JsonSerializer.Serialize(pairs.ToDictionary()));
}
