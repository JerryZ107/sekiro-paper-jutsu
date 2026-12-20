using System;
using System.IO;
using System.Linq;
using System.Diagnostics;
using SoulsFormats;

if (args.Length == 0 || args[0].StartsWith("--")) {
    Environment.ExitCode = AppendSteps.Run(args);
    return;
}

if (args.Length is not (3 or 4))
    throw new ArgumentException("AshinaStep <vanilla Sekiro> <Ashina mod> <output mods directory> [base mods directory]");
string game = Path.GetFullPath(args[0]), mod = Path.GetFullPath(args[1]), output = Path.GetFullPath(args[2]);
string baseMods = args.Length == 4 ? Path.GetFullPath(args[3]) : game;
Directory.SetCurrentDirectory(game); // SoulsFormats loads the game's Oodle library here.
const string Main = "c0000.anibnd.dcx", High = "c0000_a000_hi.anibnd.dcx", Behavior = "c0000.behbnd.dcx";
const string Time = "a00.tae", Left = "a000_213303.hkx", Graph = @"Behaviors\c0000.hkx";
string PathOf(string root, string name) => Path.Combine(root, "chr", name);
BND4 Read(string root, string name) => BND4.Read(PathOf(root, name));
BND4 ReadBase(string name) => Read(File.Exists(PathOf(baseMods, name)) ? baseMods : game, name);
BinderFile Find(BND4 b, string name) => b.Files.Single(f => f.Name.EndsWith("\\" + name));
void Check(bool ok, string what) {
    if (!ok) throw new InvalidDataException(what);
}
foreach (string name in new[] { Main, High, Behavior }) {
    Check(!File.Exists(PathOf(output, name)), "Use an empty output directory");
}
Directory.CreateDirectory(Path.Combine(output, "chr"));

byte[] Transform(string script, byte[] bytes) {
    var work = Directory.CreateTempSubdirectory("bi-step");
    try {
        var src = Path.Combine(work.FullName, "original.hkx");
        var dst = Path.Combine(work.FullName, "patched.hkx");
        File.WriteAllBytes(src, bytes);
        using var process = Process.Start(new ProcessStartInfo("python") {
            UseShellExecute = false, CreateNoWindow = true,
            ArgumentList = { Path.Combine(AppContext.BaseDirectory, script), src, dst }
        });
        process.WaitForExit();
        Check(process.ExitCode == 0, $"{script} failed");
        return File.ReadAllBytes(dst);
    } finally {
        work.Delete(true);
    }
}

var hi = ReadBase(High);
var left = Find(hi, Left);
var clip = Find(Read(mod, High), Left).Bytes.ToArray();
var main = ReadBase(Main);
var timeFile = Find(main, Time);
var tae = TAE.Read(timeFile.Bytes);
var sourceTime = Find(Read(mod, Main), Time).Bytes;
var additions = new[] { (id: 213305, data: clip), (id: 213306, data: Transform("mirror.py", clip)) };
var donors = new System.Collections.Generic.List<TAE.Animation>();
foreach (var (id, data) in additions) {
    int fileId = 1000000000 + id;
    Check(!hi.Files.Any(f => f.ID == fileId || f.Name.EndsWith($@"\a000_{id}.hkx")), $"Occupied clip {id}");
    hi.Files.Insert(hi.Files.FindIndex(f => f.ID > fileId),
        new BinderFile(left.Flags, fileId, left.Name.Replace(Left, $"a000_{id}.hkx"), data));
    // Parse twice so the timelines have independent event groups.
    var donor = TAE.Read(sourceTime).Animations.Single(a => a.ID == 213303);
    Check(donor.MiniHeader is TAE.Animation.AnimMiniHeader.Standard { ImportsHKX: false }
        && donor.Events.Count == 41 && !tae.Animations.Any(a => a.ID == id), "Unexpected timeline");
    donor.ID = id;
    donor.AnimFileName = $"a000_{id}.hkt";
    StepTiming.SetWindow(donor);
    donors.Add(donor);
    tae.Animations.Insert(tae.Animations.FindIndex(a => a.ID > id), donor);
}
hi.Write(PathOf(output, High));
timeFile.Bytes = tae.Write();
main.Write(PathOf(output, Main));

var behavior = ReadBase(Behavior);
var graph = Find(behavior, Graph);
graph.Bytes = Transform("behavior.py", graph.Bytes.ToArray());
behavior.Write(PathOf(output, Behavior));

// Reopen the actual compressed outputs. No other binder member may change.
foreach (var (name, changed) in new[] { (High, ""), (Main, Time), (Behavior, Graph) }) {
    var old = ReadBase(name);
    var result = Read(output, name);
    Check(result.Files.Count == old.Files.Count + (name == High ? additions.Length : 0), name);
    foreach (var before in old.Files) {
        var after = result.Files.Single(f => f.ID == before.ID);
        Check(after.Name == before.Name && after.Flags == before.Flags && (before.Name.EndsWith("\\" + changed)
            || before.Bytes.Span.SequenceEqual(after.Bytes.Span)), before.Name);
    }
    if (name == High) {
        foreach (var (id, data) in additions)
            Check(Find(result, $"a000_{id}.hkx").Bytes.Span.SequenceEqual(data), $"clip {id}");
    }
    if (name == Behavior) Check(Find(result, Graph).Bytes.Span.SequenceEqual(graph.Bytes.Span), Graph);
    if (name == Main) {
        var actual = TAE.Read(Find(result, Time).Bytes);
        var expected = TAE.Read(Find(old, Time).Bytes);
        Check(actual.Animations.Count == expected.Animations.Count + donors.Count, Time);
        var original = TAE.Read(Find(result, Time).Bytes);
        original.Animations.RemoveAll(a => additions.Any(pair => a.ID == pair.id));
        Check(original.Write().AsSpan().SequenceEqual(expected.Write()), "Existing timelines changed");
        foreach (var a in expected.Animations.Concat(donors)) {
            var saved = actual.Animations.Single(x => x.ID == a.ID);
            Check(a.AnimFileName == saved.AnimFileName && a.MiniHeader.Type == saved.MiniHeader.Type
                && a.Events.Count == saved.Events.Count && a.EventGroups.Count == saved.EventGroups.Count, $"TAE {a.ID}");
            foreach (var (x, y) in a.Events.Zip(saved.Events))
                Check(x.Type == y.Type && x.Unk04 == y.Unk04 && x.StartTime == y.StartTime && x.EndTime == y.EndTime
                    && x.GetParameterBytes(false).SequenceEqual(y.GetParameterBytes(false)), $"TAE {a.ID} event {x.Type}");
        }
    }
    Console.WriteLine($"Verified {name} ({result.Files.Count} entries)");
}
