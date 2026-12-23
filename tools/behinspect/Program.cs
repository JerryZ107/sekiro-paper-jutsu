using System;
using System.Collections.Generic;
using System.Linq;
using System.Xml.Linq;

// BehInspect analyze <file.xml>
// Semantically locate the sidestep injection anchors in a Havok hktagfile XML:
//  - clip generators a000_213300..213306 (object id + animationInternalId)
//  - variableNames index of "Selector_GroundJumpType"
//  - the hkbVariableBindingSet (memberPath=selectedGeneratorIndex) that binds that variable
//    and the hkbManualSelectorGenerator it drives (generators count + member object ids)
//  - animationNames array (count) and the entry text at the anchor clip's internalId
class Program
{
    static string TypeName(XDocument d, string typeRef)
    {
        var t = d.Descendants("type").FirstOrDefault(x => (string)x.Attribute("id") == typeRef);
        if (t == null) return typeRef;
        var n = t.Element("name");
        return n?.Attribute("value")?.Value ?? typeRef;
    }
    static string PointerId(XElement el)
    {
        var p = el?.Element("pointer");
        return p == null ? null : (string)p.Attribute("id");
    }
    static int InternalId(XElement clipGen)
    {
        var f = clipGen.Descendants("field").FirstOrDefault(x => (string)x.Attribute("name") == "animationInternalId");
        var i = f?.Element("integer");
        return i == null ? -1 : int.Parse((string)i.Attribute("value"));
    }
    static string ClipName(XElement clipGen)
    {
        var f = clipGen.Descendants("field").FirstOrDefault(x => (string)x.Attribute("name") == "name");
        var s = f?.Element("string");
        return s == null ? null : (string)s.Attribute("value");
    }
    static void DumpSelector(XDocument d, Dictionary<string, XElement> obj, string selId)
    {
        var sel = obj[selId];
        var rec = sel.Element("record");
        var nameF = rec.Descendants("field").FirstOrDefault(x => (string)x.Attribute("name") == "name");
        var nameS = nameF?.Element("string");
        Console.WriteLine($"selector {selId} name={nameS?.Attribute("value")}");
        var genF = rec.Descendants("field").FirstOrDefault(x => (string)x.Attribute("name") == "generators");
        var arr = genF?.Element("array");
        if (arr == null) { Console.WriteLine("  no generators array"); return; }
        Console.WriteLine($"  generators count={arr.Attribute("count")}");
        int i = 0;
        foreach (var child in arr.Elements("pointer")) {
            var id = (string)child.Attribute("id");
            // try to read the wrapped clip name via nested generator -> clip
            var member = obj.TryGetValue(id, out var m) ? m : null;
            string clipInfo = "";
            if (member != null) {
                var clipPtr = member.Descendants("pointer").FirstOrDefault();
                var clipId = (string)clipPtr?.Attribute("id");
                var clipObj = clipId != null && obj.TryGetValue(clipId, out var co) ? co : null;
                clipInfo = clipId != null ? $" ->clip {ClipName(clipObj)}" : "";
            }
            Console.WriteLine($"    [{i}] {id}{clipInfo}");
            i++;
        }
    }
    static int Main(string[] args)
    {
        if (args.Length >= 3 && args[0] == "merge") {
            byte[] input = System.IO.File.ReadAllBytes(args[1]);
            byte[] output = XmlMerge.Merge(input);
            XmlMerge.Verify(output);
            System.IO.File.WriteAllBytes(args[2], output);
            Console.WriteLine($"merged {args[1]} ({input.Length}) -> {args[2]} ({output.Length}); verify OK");
            return 0;
        }
        if (args.Length < 2 || args[0] != "analyze") {
            Console.Error.WriteLine("usage: BehInspect analyze <file.xml> | merge <in.xml> <out.xml>");
            return 2;
        }
        XDocument d = XDocument.Load(args[1]);
        var root = d.Root; // hktagfile
        var obj = new Dictionary<string, XElement>();
        foreach (var o in root.Elements("object")) {
            var id = (string)o.Attribute("id");
            if (id != null) obj[id] = o;
        }
        Console.WriteLine($"objects={obj.Count}");

        // clip generators of interest
        var wanted = new HashSet<string>{"a000_213300","a000_213301","a000_213302","a000_213303","a000_213304","a000_213305","a000_213306"};
        Console.WriteLine("--- clip generators (a000_213300..06) ---");
        foreach (var o in obj.Values) {
            if (TypeName(d, (string)o.Attribute("typeid")) != "hkbClipGenerator") continue;
            var nm = ClipName(o);
            if (nm != null && wanted.Contains(nm))
                Console.WriteLine($"  {o.Attribute("id")}  name={nm}  internalId={InternalId(o)}");
        }

        // find hkbBehaviorGraphStringData (variableNames + animationNames)
        Console.WriteLine("--- string data object ---");
        foreach (var o in obj.Values) {
            if (TypeName(d, (string)o.Attribute("typeid")) != "hkbBehaviorGraphStringData") continue;
            var sid = (string)o.Attribute("id");
            var rec = o.Element("record");
            foreach (var f in rec.Elements("field")) {
                var fn = (string)f.Attribute("name");
                if (fn != "variableNames" && fn != "animationNames") continue;
                var arr = f.Element("array");
                if (arr == null) { Console.WriteLine($"  {sid}.{fn}: (none)"); continue; }
                int cnt = (string)arr.Attribute("count") != null ? int.Parse((string)arr.Attribute("count")) : -1;
                Console.WriteLine($"  {sid}.{fn} count={cnt}");
                if (fn == "variableNames") {
                    int idx = 0;
                    foreach (var s in arr.Elements("string")) {
                        var v = (string)s.Attribute("value");
                        if (v == "Selector_GroundJumpType") Console.WriteLine($"    variableNames[{idx}] = Selector_GroundJumpType");
                        idx++;
                    }
                }
            }
        }

        // find variable binding sets with memberPath=selectedGeneratorIndex and variableIndex=137
        Console.WriteLine("--- variable binding sets (selectedGeneratorIndex) ---");
        int targetVar = -1;
        // recompute variable index
        foreach (var o in obj.Values) {
            if (TypeName(d, (string)o.Attribute("typeid")) != "hkbBehaviorGraphStringData") continue;
            var rec = o.Element("record");
            var vn = rec.Elements("field").FirstOrDefault(x => (string)x.Attribute("name") == "variableNames")?.Element("array");
            if (vn == null) continue;
            int idx = 0;
            foreach (var s in vn.Elements("string")) {
                if ((string)s.Attribute("value") == "Selector_GroundJumpType") targetVar = idx;
                idx++;
            }
            break;
        }
        Console.WriteLine($"target variableIndex(Selector_GroundJumpType)={targetVar}");
        foreach (var o in obj.Values) {
            if (TypeName(d, (string)o.Attribute("typeid")) != "hkbVariableBindingSet") continue;
            var rec = o.Element("record");
            var mp = rec.Elements("field").FirstOrDefault(x => (string)x.Attribute("name") == "memberPath")?.Element("string");
            var mpi = rec.Elements("field").FirstOrDefault(x => (string)x.Attribute("name") == "variableIndex");
            string memberPath = mp?.Attribute("value")?.Value;
            int varIndex = -1;
            var iv = mpi?.Element("integer");
            if (iv != null) varIndex = int.Parse((string)iv.Attribute("value"));
            if (memberPath != "selectedGeneratorIndex") continue;
            string mark = varIndex == targetVar ? "  <<< binds Selector_GroundJumpType" : "";
            // what object does it bind? look for a pointer child
            string bindsTo = null;
            foreach (var f in rec.Elements("field")) {
                var p = f.Element("pointer");
                if (p != null) { bindsTo = (string)p.Attribute("id"); break; }
            }
            Console.WriteLine($"  {o.Attribute("id")} memberPath={memberPath} variableIndex={varIndex} bindsTo={bindsTo}{mark}");
            if (varIndex == targetVar && bindsTo != null && obj.ContainsKey(bindsTo)) DumpSelector(d, obj, bindsTo);
        }
        return 0;
    }
}
