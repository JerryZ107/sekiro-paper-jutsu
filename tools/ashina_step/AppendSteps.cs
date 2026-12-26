using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using SoulsFormats;

static class AppendSteps
{
    const string High = "chr/c0000_a000_hi.anibnd.dcx", Main = "chr/c0000.anibnd.dcx";
    const string Behavior = "chr/c0000.behbnd.dcx", Script = "action/script/c0000_transition.hks";
    static readonly int[] Ids = { 213305, 213306 };
    static readonly UTF8Encoding Utf8 = new(false, true);

    static void Require(bool ok, string message)
    {
        if (!ok) throw new InvalidDataException(message);
    }

    static byte[] Resource(string path)
    {
        using var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream(Path.GetFileName(path))
            ?? throw new FileNotFoundException(path);
        using var buf = new MemoryStream();
        stream.CopyTo(buf);
        return buf.ToArray();
    }

    static BinderFile Member(BND4 b, string suffix) =>
        b.Files.Single(f => f.Name.EndsWith("\\" + suffix, StringComparison.OrdinalIgnoreCase));

    // The reference patch only appends data and relocates the binding and selector
    // arrays. Carry over all other DATA bytes when the original HKX layout matches.
    static byte[] AppendGraph(byte[] old, byte[] template)
    {
        const int end = 2586960, max = 11676;
        const string layout = "9479575DEFB5867B07E85027C7E45B69A752E998FDD71EF62C5CF3319BA80FE5";
        if (old.Length == template.Length && old.AsSpan(end).SequenceEqual(template.AsSpan(end))
            && BitConverter.ToInt32(old, max) == 7) return old;
        Require(old.Length == 3047444 && old.AsSpan(8, 16).SequenceEqual(template.AsSpan(8, 16))
            && Convert.ToHexString(SHA256.HashData(old.AsSpan(end))) == layout
            && BitConverter.ToInt32(old, max) == 5, "Unsupported or occupied GroundStep selector");
        foreach (var (offset, size) in new[] { (33104, 2324 * 8), (807384, 264), (807648, 48) })
            Require(old.AsSpan(32 + offset, size).SequenceEqual(template.AsSpan(32 + offset, size)),
                "Custom binding or selector array");
        var merged = template.ToArray();
        old.AsSpan(32, end - 32).CopyTo(merged.AsSpan(32));
        merged[max] = 7;
        return merged;
    }

    static byte[] AppendBinder(string path, byte[] input, byte[] fallback)
    {
        var b = BND4.Read(input);
        var donor = BND4.Read(fallback);
        bool added = false;
        if (path == High) {
            foreach (int id in Ids) {
                var clip = Member(donor, $"a000_{id}.hkx");
                var existing = b.Files.SingleOrDefault(f => f.ID == clip.ID ||
                    string.Equals(Path.GetFileName(f.Name), Path.GetFileName(clip.Name), StringComparison.OrdinalIgnoreCase));
                if (existing != null) {
                    Require(existing.ID == clip.ID && existing.Name == clip.Name &&
                        existing.Bytes.Span.SequenceEqual(clip.Bytes.Span), $"Clip conflict {id}");
                    continue;
                }
                int pos = b.Files.FindIndex(f => f.ID > clip.ID);
                b.Files.Insert(pos < 0 ? b.Files.Count : pos, clip);
                added = true;
            }
        } else if (path == Main) {
            var changed = Member(b, "a00.tae");
            var tae = TAE.Read(changed.Bytes);
            var source = TAE.Read(Member(donor, "a00.tae").Bytes);
            var original = tae.Write();
            var inserted = new List<int>();
            var upgraded = new Dictionary<int, TAE.Animation>();
            foreach (int id in Ids) {
                var entry = source.Animations.Single(a => a.ID == id);
                int pos = tae.Animations.FindIndex(a => a.ID == id);
                if (pos >= 0) {
                    var prior = tae.Write();
                    var previous = tae.Animations[pos];
                    tae.Animations[pos] = entry;
                    if (prior.AsSpan().SequenceEqual(tae.Write())) continue;
                    // Upgrade only an exact match for the previous release.
                    StepTiming.SetWindow(entry, original: true);
                    Require(prior.AsSpan().SequenceEqual(tae.Write()), $"Timeline conflict {id}");
                    StepTiming.SetWindow(entry);
                    upgraded.Add(id, previous);
                    continue;
                }
                pos = tae.Animations.FindIndex(a => a.ID > id);
                tae.Animations.Insert(pos < 0 ? tae.Animations.Count : pos, entry);
                inserted.Add(id);
            }
            if (inserted.Count > 0 || upgraded.Count > 0) {
                changed.Bytes = tae.Write();
                var verify = TAE.Read(changed.Bytes);
                Require(changed.Bytes.Span.SequenceEqual(verify.Write()), "Timeline roundtrip mismatch");
                verify.Animations.RemoveAll(a => inserted.Contains((int)a.ID));
                foreach (var (id, previous) in upgraded)
                    verify.Animations[verify.Animations.FindIndex(a => a.ID == id)] = previous;
                Require(original.AsSpan().SequenceEqual(verify.Write()), "Existing animation events changed");
                added = true;
            }
        } else {
            const string binarySuffix = @"\Behaviors\c0000.hkx", xmlSuffix = @"\Behaviors\c0000.xml";
            var graphs = b.Files.Where(f => f.Name.EndsWith(binarySuffix, StringComparison.OrdinalIgnoreCase)
                || f.Name.EndsWith(xmlSuffix, StringComparison.OrdinalIgnoreCase)).ToList();
            Require(graphs.Count == 1, "Unsupported behavior graph: expected one Behaviors\\c0000.hkx or Behaviors\\c0000.xml");
            var changed = graphs[0];
            byte[] graph;
            if (changed.Name.EndsWith(xmlSuffix, StringComparison.OrdinalIgnoreCase)) {
                // Resurrection-style graphs are editable Havok XML. Append semantically
                // to that text instead of demanding the vanilla binary HKX layout.
                graph = BehaviorXml.Append(changed.Bytes.ToArray());
            } else {
                graph = AppendGraph(changed.Bytes.ToArray(), Member(donor, @"Behaviors\c0000.hkx").Bytes.ToArray());
            }
            added = !graph.AsSpan().SequenceEqual(changed.Bytes.Span);
            changed.Bytes = graph;
        }
        if (!added) return input;
        var bytes = b.Write();
        var after = BND4.Read(bytes);
        Require(after.Files.Count == b.Files.Count, "Binder size mismatch");
        foreach (var (a, z) in b.Files.Zip(after.Files))
            Require(a.ID == z.ID && a.Name == z.Name && a.Flags == z.Flags &&
                a.Bytes.Span.SequenceEqual(z.Bytes.Span), $"Binder mismatch {a.Name}");
        return bytes;
    }

    // Selector 6 also means a diagonal jump outside GroundStep. Keep the
    // existing step-attack window and priority in both ground attack paths.
    static byte[] RouteSidestepAttacks(byte[] input)
    {
        string s = Utf8.GetString(input);
        string nl = s.Contains("\r\n") ? "\r\n" : "\n";
        const string start = "elseif next_behavior == BEH_A_GROUND_ATTACK then";
        const string end = "elseif next_behavior == BEH_A_GROUND_RELEASE_ATTACK then";
        int a = s.IndexOf(start, StringComparison.Ordinal);
        int b = s.IndexOf(end, StringComparison.Ordinal);
        Require(a >= 0 && b > a && a == s.LastIndexOf(start, StringComparison.Ordinal)
            && b == s.LastIndexOf(end, StringComparison.Ordinal), "Ambiguous ground attack dispatcher");
        string body = s[a..b];
        string gate = "elseif env(3036, SP_EF_REF_TAE_TRANSITION_STEP_ATTACK) == TRUE then" + nl;
        const string attack = "                FireEvent(\"W_GroundStepAttack\")";
        const string marker = "-- BI left sidestep attack";
        string left = gate + "                " + marker + nl
            + "                if current_hkb_state == HKB_STATE_GROUND_STEP and hkbGetVariable(\"Selector_GroundJumpType\") == 6 then" + nl
            + "                    FireEvent(\"W_GroundAttackCombo3\")" + nl;
        string fallback = "                else" + nl + "    " + attack + nl + "                end" + nl;
        // Resurrection's first cut (AtkParam_Pc 5000010) has deflectedAction 1.
        // Set the selector explicitly: no preceding guard reaction set it here.
        string routed = left
            + "                elseif current_hkb_state == HKB_STATE_GROUND_STEP and hkbGetVariable(\"Selector_GroundJumpType\") == 7 then" + nl
            + "                    SetVariable(\"Selector_DeflectedDir\", SELECTOR_DEFLECTED_DIR_R)" + nl
            + "                    FireEvent(\"W_EasyDeflectedAtk\")" + nl + fallback;
        Require(body.Split("SP_EF_REF_TAE_TRANSITION_STEP_ATTACK").Length == 3,
            "Unexpected step attack windows");
        string updated = routed.Replace("FireEvent(\"W_GroundAttackCombo3\")", "_BI_FireLeftAttack()");
        string helper = Utf8.GetString(Resource("left_attack.hks")).ReplaceLineEndings(nl) + nl;
        const string validate = "function Validate(current_hkb_state)";
        const string pick = "        local nextBehavior = f2_local0()";
        string decision = pick + nl + "        nextBehavior = _BI_LeftAttackDecision(current_hkb_state, nextBehavior)";
        string press = "[BEH_A_GROUND_ATTACK] = function (current_hkb_state)" + nl
            + "    if (env(1106, ACTION_ARM_ATTACK) == TRUE or ";
        string buffered = press + "_BI_LeftAttackPending and _BI_LeftAttackWindow(current_hkb_state) or ";
        Require(s.Split(validate).Length == 2 && s.Split(pick).Length == 2 && s.Split(press).Length == 2,
            "Custom attack validation");
        if (body.Split(updated).Length == 3) {
            Require(s.Contains(helper + validate) && s.Contains(decision) && s.Contains(buffered),
                "Modified left attack validation");
            return input;
        }
        Require(!s.Contains("_BI_LeftAttack") && !s.Contains("_BI_FireLeftAttack"), "Partial left attack patch");
        string original = body.Contains(routed) ? routed : body.Contains(marker) ? left + fallback : gate + attack + nl;
        Require(body.Split(original).Length == 3, "Custom step attack dispatcher");
        s = s[..a] + body.Replace(original, updated) + s[b..];
        return Utf8.GetBytes(s.Replace(validate, helper + validate).Replace(pick, decision).Replace(press, buffered));
    }

    static byte[] AppendScript(byte[] input)
    {
        string s = Utf8.GetString(input);
        string nl = s.Contains("\r\n") ? "\r\n" : "\n";
        string helper = Utf8.GetString(Resource("ashina_step.hks")).ReplaceLineEndings(nl);
        const string condition = "_BI_CanSidestep(current_hkb_state) or ";
        string branch = "elseif _BI_SidestepRequested() then" + nl + "            _BI_FireSidestep()" + nl + "        ";
        if (s.Contains("_BI_")) {
            Require(s.Contains(helper) && s.Contains(condition) && s.Contains(branch),
                "Incomplete or incompatible sidestep script");
            return input;
        }
        int Unique(string pattern) {
            var matches = Regex.Matches(s, pattern, RegexOptions.Multiline, TimeSpan.FromSeconds(2));
            Require(matches.Count == 1, "Unknown or ambiguous ground step script");
            return matches[0].Index + matches[0].Length;
        }
        int a = Unique(@"^[ \t]*elseif\s+next_behavior\s*==\s*BEH_A_GROUND_STEP\s+then\b");
        int b = Unique(@"^[ \t]*elseif\s+next_behavior\s*==\s*BEH_A_WALL_JUMP\s+then\b");
        int v = Unique(@"^[ \t]*(?:end\s*,\s*)?\[\s*BEH_A_GROUND_STEP\s*\]\s*=\s*function\s*\(\s*current_hkb_state\s*\)\s*if\s*\(");
        Require(a < b && b < v, "Unexpected transition order");
        var call = Regex.Matches(s[a..b], @"(?m)^([ \t]*)else\s+_fireGroundStep\s*\(\s*current_hkb_state\s*\)");
        Require(call.Count == 1, "Custom ground step dispatcher");
        int p = a + call[0].Index + call[0].Groups[1].Length;
        int start = s.StartsWith('\uFEFF') ? 1 : 0;
        string patched = s.Insert(v, condition).Insert(p, branch).Insert(start, helper + nl);
        Require(patched.Remove(start, helper.Length + nl.Length).Remove(p, branch.Length)
            .Remove(v, condition.Length) == s, "Original script did not round-trip");
        return Utf8.GetBytes(patched);
    }

    static string ModPath(string game)
    {
        string ini = Path.Combine(game, "modengine.ini");
        if (!File.Exists(ini)) return Path.Combine(game, "mods");
        string text = File.ReadAllText(ini);
        Require(!Regex.IsMatch(text, @"(?im)^\s*(useModOverrideDirectory\s*=\s*0|loadUXMFiles\s*=\s*1)\b"),
            "Non-standard loader. Specify the active mods directory explicitly.");
        var m = Regex.Matches(text, @"(?im)^[ \t]*modOverrideDirectory[ \t]*=[ \t]*""?([^"";\r\n]+)");
        Require(m.Count == 1, "Specify the active mods directory explicitly");
        string rel = m[0].Groups[1].Value.Trim().TrimStart('\\', '/');
        Require(rel.Length > 0 && !Path.IsPathRooted(rel) && !rel.Split('\\','/').Contains(".."),
            "Invalid modOverrideDirectory");
        return Path.GetFullPath(rel, game);
    }

    static void Install(string game, string mods, bool apply, string stage = null)
    {
        Directory.SetCurrentDirectory(game);
        Console.WriteLine($"Target: {mods}");
        var edits = new List<(string Path, byte[] Before, byte[] After)>();
        foreach (string rel in new[] { High, Main, Behavior, Script }) {
            string file = Path.Combine(mods, rel);
            Console.Write($"{rel}: ");
            Require(!Directory.Exists(file), "Expected a file, found a directory");
            byte[] old = File.Exists(file) ? File.ReadAllBytes(file) : null;
            byte[] fallback = Resource(rel);
            byte[] result = old == null || old.AsSpan().SequenceEqual(fallback)
                ? fallback : rel == Script ? AppendScript(old) : AppendBinder(rel, old, fallback);
            if (rel == Script) result = RouteSidestepAttacks(result);
            if (old != null && old.AsSpan().SequenceEqual(result)) {
                Console.WriteLine("already present");
                continue;
            }
            Console.WriteLine(old == null ? "add" : "append");
            edits.Add((rel, old, result));
        }
        if (stage != null) {
            // The startup worker owns the live files. Even a delayed helper
            // can only write to the fresh staging directory, never to mods.
            Require(Process.GetProcessesByName("sekiro").Length <= 1, "Another Sekiro session is running");
            Require(Directory.Exists(stage) && !Directory.EnumerateFileSystemEntries(stage).Any(),
                "Expected an empty staging folder");
            foreach (var e in edits) {
                string path = Path.Combine(stage, "pending", e.Path);
                Directory.CreateDirectory(Path.GetDirectoryName(path));
                File.WriteAllBytes(path, e.After);
                Require(File.ReadAllBytes(path).AsSpan().SequenceEqual(e.After), "Staging mismatch");
                if (e.Before == null) continue;
                string original = Path.Combine(stage, e.Path);
                Directory.CreateDirectory(Path.GetDirectoryName(original));
                File.WriteAllBytes(original, e.Before);
                Require(File.ReadAllBytes(original).AsSpan().SequenceEqual(e.Before), "Backup mismatch");
            }
            File.WriteAllLines(Path.Combine(stage, "new-files.txt"), edits.Where(e => e.Before == null).Select(e => e.Path));
            File.WriteAllText(Path.Combine(stage, "target.txt"), mods);
            return;
        }
        if (!apply || edits.Count == 0) {
            Console.WriteLine($"No files written. Pending: {edits.Count}");
            return;
        }
        Require(Process.GetProcessesByName("sekiro").Length == 0, "Exit Sekiro first");
        string backup = Path.Combine(game, "BI-step-backup", DateTime.Now.ToString("yyyyMMdd-HHmmss-fffffff"));
        Console.WriteLine($"Backup: {backup}");
        Directory.CreateDirectory(backup);
        File.WriteAllLines(Path.Combine(backup, "new-files.txt"), edits.Where(e => e.Before == null).Select(e => e.Path));
        File.WriteAllText(Path.Combine(backup, "target.txt"), mods);
        foreach (var e in edits) {
            if (e.Before == null) continue;
            var original = Path.Combine(backup, e.Path);
            Directory.CreateDirectory(Path.GetDirectoryName(original));
            File.WriteAllBytes(original, e.Before);
            Require(File.ReadAllBytes(original).AsSpan().SequenceEqual(e.Before), "Backup mismatch");
        }
        var changed = new Stack<(string File, byte[] Before)>();
        try {
            foreach (var e in edits) {
                string file = Path.Combine(mods, e.Path);
                Directory.CreateDirectory(Path.GetDirectoryName(file));
                string tmp = file + "." + Guid.NewGuid().ToString("N") + ".tmp";
                try {
                    File.WriteAllBytes(tmp, e.After);
                    Require(Process.GetProcessesByName("sekiro").Length == 0, "Exit Sekiro first");
                    if (e.Before != null) {
                        Require(File.ReadAllBytes(file).AsSpan().SequenceEqual(e.Before), $"Changed during install: {file}");
                        File.Replace(tmp, file, null);
                    } else File.Move(tmp, file);
                    changed.Push((file, e.Before));
                    Require(File.ReadAllBytes(file).AsSpan().SequenceEqual(e.After), $"Verification failed: {file}");
                } finally {
                    if (File.Exists(tmp)) File.Delete(tmp);
                }
            }
        } catch {
            foreach (var (file, before) in changed) {
                try {
                    if (before == null) File.Delete(file);
                    else File.WriteAllBytes(file, before);
                } catch (Exception ex) {
                    Console.Error.WriteLine($"Rollback failed for {file}. Backup: {backup}. {ex.Message}");
                }
            }
            throw;
        }
        Console.WriteLine("Installed and verified.");
    }

    public static int Run(string[] args)
    {
        bool interactive = args.Length == 0;
        try {
            bool prepare = args.Length is 3 or 4 && args[0] == "--prepare";
            Require(interactive || prepare || (args.Length is 2 or 3 && args[0] is "--apply" or "--check"),
                "AshinaStep --check|--apply <Sekiro folder> [active mods folder]");
            string game = Path.GetFullPath(interactive ? AppContext.BaseDirectory : args[1]);
            Require(File.Exists(Path.Combine(game, "sekiro.exe")), "Place AshinaStep.exe beside sekiro.exe");
            // The installer has staged, but not published, the new INI.
            string mods = prepare && args.Length == 4 ? Path.GetFullPath(args[3])
                : args.Length == 3 && !prepare ? Path.GetFullPath(args[2]) : ModPath(game);
            Require(!Path.TrimEndingDirectorySeparator(game).Equals(Path.TrimEndingDirectorySeparator(mods),
                StringComparison.OrdinalIgnoreCase), "Use a mod directory separate from the game");
            Install(game, mods, interactive || args[0] == "--apply", prepare ? Path.GetFullPath(args[2]) : null);
            return 0;
        } catch (Exception ex) {
            Console.Error.WriteLine($"Stopped: {ex.Message}");
            return 1;
        } finally {
            if (interactive && !Console.IsInputRedirected) {
                Console.WriteLine("Press Enter to close.");
                Console.ReadLine();
            }
        }
    }
}
