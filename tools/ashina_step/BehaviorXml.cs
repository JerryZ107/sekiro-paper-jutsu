using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Xml.Linq;

// Appends the two sidesteps to a Havok hktagfile behavior graph stored as XML.
// Existing bytes stay untouched; only the two arrays, one bound and four new objects change.
static class BehaviorXml
{
    const string AnchorClip = "a000_213303";
    const int AnchorAnim = 213303;
    const int RightAnchorAnim = 213304;
    const int GroundJumpVar = 137;
    const string VarName = "Selector_GroundJumpType";
    const string SelectorName = "GroundStep Selector";
    const int RequiredMax = 7;

    static readonly int[] NewAnims = { 213305, 213306 };
    static readonly string[] NewClipNames = { "a000_213305", "a000_213306" };
    static readonly string[] NewWrapperNames = { "GroundStep_Ashina_L_CMSG", "GroundStep_Ashina_R_CMSG" };
    static readonly UTF8Encoding StrictUtf8 = new(false, true);

    static void Require(bool ok, string message)
    {
        if (!ok) throw new InvalidDataException(message);
    }

    static XElement Field(XElement obj, string name)
    {
        Require(obj != null && obj.Name.LocalName == "record", "Expected a behavior record");
        var f = obj.Elements("field").FirstOrDefault(x => (string)x.Attribute("name") == name);
        Require(f != null, $"Missing behavior field {name}");
        return f;
    }

    static XElement Array(XElement obj, string name)
    {
        var a = Field(obj, name).Element("array");
        Require(a != null, $"Behavior field {name} has no array");
        return a;
    }

    static int CountAttr(XElement array)
    {
        var raw = (string)array.Attribute("count");
        Require(int.TryParse(raw, out int n) && n >= 0, "Invalid behavior array count");
        return n;
    }

    static string StringValue(XElement field)
    {
        var s = field.Element("string");
        Require(s != null, "Expected behavior string");
        return (string)s.Attribute("value");
    }

    static int IntValue(XElement field)
    {
        var i = field.Element("integer");
        Require(i != null && int.TryParse((string)i.Attribute("value"), out _), "Expected behavior integer");
        return int.Parse((string)i.Attribute("value"));
    }

    static List<string> Pointers(XElement array)
    {
        var list = new List<string>();
        foreach (var child in array.Elements())
        {
            Require(child.Name.LocalName == "pointer", "Unexpected array member in pointer array");
            list.Add((string)child.Attribute("id"));
        }
        return list;
    }

    static string TypeName(XDocument doc, XElement obj)
    {
        string id = (string)obj.Attribute("typeid");
        var t = doc.Root.Elements("type").FirstOrDefault(x => (string)x.Attribute("id") == id);
        return (string)t?.Element("name")?.Attribute("value") ?? id;
    }

    sealed class Graph
    {
        public XDocument Doc;
        public Dictionary<string, XElement> Objs;
        public XElement StringData, GraphData, AnchorClip, AnchorWrapper, Selector;
        public List<string> AnimNames, VariableNames, SelectorIds;
        public int AnchorInternalId, BoundMin, BoundMax;
        public string BindingsId;
    }

    static Graph Read(byte[] bytes)
    {
        var g = new Graph();
        int start = bytes.Length >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF ? 3 : 0;
        string text = StrictUtf8.GetString(bytes, start, bytes.Length - start);
        Require(StrictUtf8.GetByteCount(text) == bytes.Length - start, "Behavior XML is not UTF-8");
        g.Doc = XDocument.Parse(text);
        Require(g.Doc.Root?.Name.LocalName == "hktagfile", "Not a Havok hktagfile XML");
        g.Objs = new Dictionary<string, XElement>();
        foreach (var o in g.Doc.Root.Elements("object"))
        {
            string id = (string)o.Attribute("id");
            Require(id != null && !g.Objs.ContainsKey(id), "Duplicate or missing behavior object id");
            g.Objs.Add(id, o);
        }

        var strings = g.Objs.Values.Where(o => TypeName(g.Doc, o) == "hkbBehaviorGraphStringData").ToList();
        var graphs = g.Objs.Values.Where(o => TypeName(g.Doc, o) == "hkbBehaviorGraphData").ToList();
        Require(strings.Count == 1 && graphs.Count == 1, "Expected one behavior graph and string table");
        g.StringData = strings[0];
        g.GraphData = graphs[0];

        var names = Array(g.StringData.Element("record"), "variableNames");
        g.VariableNames = names.Elements("string").Select(s => (string)s.Attribute("value")).ToList();
        Require(CountAttr(names) == g.VariableNames.Count, "variableNames count mismatch");
        Require(g.VariableNames.Count > GroundJumpVar && g.VariableNames[GroundJumpVar] == VarName
            && g.VariableNames.Count(n => n == VarName) == 1, "Selector_GroundJumpType is not variable 137");

        var anims = Array(g.StringData.Element("record"), "animationNames");
        g.AnimNames = anims.Elements("string").Select(s => (string)s.Attribute("value")).ToList();
        Require(CountAttr(anims) == g.AnimNames.Count, "animationNames count mismatch");

        var infos = Array(g.GraphData.Element("record"), "variableInfos");
        var bounds = Array(g.GraphData.Element("record"), "variableBounds");
        Require(CountAttr(infos) == g.VariableNames.Count && infos.Elements("record").Count() == g.VariableNames.Count
            && CountAttr(bounds) == g.VariableNames.Count && bounds.Elements("record").Count() == g.VariableNames.Count,
            "Variable table size mismatch");
        Require(IntValue(Field(infos.Elements("record").ElementAt(GroundJumpVar), "type")) == 2,
            "Selector_GroundJumpType is not an integer variable");
        var bound = bounds.Elements("record").ElementAt(GroundJumpVar);
        g.BoundMin = IntValue(Field(Field(bound, "min").Element("record"), "value"));
        g.BoundMax = IntValue(Field(Field(bound, "max").Element("record"), "value"));
        Require(g.BoundMin == 0 && g.BoundMax >= 0, "Unexpected GroundStep variable bounds");

        var clips = g.Objs.Values.Where(o => TypeName(g.Doc, o) == "hkbClipGenerator").ToList();
        var anchors = clips.Where(o => StringValue(Field(o.Element("record"), "name")) == AnchorClip).ToList();
        Require(anchors.Count == 1, "Expected one a000_213303 clip generator");
        g.AnchorClip = anchors[0];
        Require(StringValue(Field(g.AnchorClip.Element("record"), "animationName")) == AnchorClip, "Unexpected anchor animationName");
        g.AnchorInternalId = IntValue(Field(g.AnchorClip.Element("record"), "animationInternalId"));
        Require(g.AnchorInternalId >= 0 && g.AnchorInternalId < g.AnimNames.Count
            && g.AnimNames[g.AnchorInternalId].EndsWith(AnchorClip + ".hkx", StringComparison.OrdinalIgnoreCase),
            "Anchor animationInternalId does not point at a000_213303.hkx");

        var wrappers = g.Objs.Values.Where(o => TypeName(g.Doc, o) == "CustomManualSelectorGenerator").ToList();
        var anchorWraps = wrappers.Where(o => IntValue(Field(o.Element("record"), "animId")) == AnchorAnim).ToList();
        Require(anchorWraps.Count == 1, "Expected one wrapper for a000_213303");
        g.AnchorWrapper = anchorWraps[0];
        Require(StringValue(Field(g.AnchorWrapper.Element("record"), "name")) == "GroundStep_L_CMSG", "Unexpected GroundStep anchor wrapper");
        var anchorWrapGens = Pointers(Array(g.AnchorWrapper.Element("record"), "generators"));
        Require(anchorWrapGens.Count == 1 && anchorWrapGens[0] == (string)g.AnchorClip.Attribute("id"), "Anchor wrapper does not generate a000_213303");

        string wrapperId = (string)g.AnchorWrapper.Attribute("id");
        var selectors = g.Objs.Values.Where(o => TypeName(g.Doc, o) == "hkbManualSelectorGenerator"
            && Pointers(Array(o.Element("record"), "generators")).Contains(wrapperId)).ToList();
        Require(selectors.Count == 1, "Anchor wrapper must belong to exactly one manual selector");
        g.Selector = selectors[0];
        Require(StringValue(Field(g.Selector.Element("record"), "name")) == SelectorName, "The anchor wrapper is not in GroundStep Selector");
        var selArr = Array(g.Selector.Element("record"), "generators");
        g.SelectorIds = Pointers(selArr);
        Require(CountAttr(selArr) == g.SelectorIds.Count, "GroundStep selector count mismatch");

        var bindingPtr = Field(g.Selector.Element("record"), "variableBindingSet").Element("pointer");
        g.BindingsId = (string)bindingPtr?.Attribute("id");
        XElement bindings = null;
        Require(g.BindingsId != null && g.Objs.TryGetValue(g.BindingsId, out bindings)
            && TypeName(g.Doc, bindings) == "hkbVariableBindingSet", "GroundStep selector has no variable bindings");
        var boundRecords = Array(bindings.Element("record"), "bindings");
        Require(CountAttr(boundRecords) == boundRecords.Elements("record").Count(), "Binding count mismatch");
        bool boundToGroundJump = boundRecords.Elements("record").Any(b =>
            StringValue(Field(b, "memberPath")) == "selectedGeneratorIndex"
            && IntValue(Field(b, "variableIndex")) == GroundJumpVar);
        Require(boundToGroundJump, "GroundStep selector is not bound to variable 137 selectedGeneratorIndex");
        return g;
    }

    static bool IsApplied(Graph g)
    {
        var clips = g.Objs.Values.Where(o => TypeName(g.Doc, o) == "hkbClipGenerator").ToList();
        var wraps = g.Objs.Values.Where(o => TypeName(g.Doc, o) == "CustomManualSelectorGenerator").ToList();
        if (g.AnimNames.Count < 2 || g.SelectorIds.Count < 8) return false;
        var clipIds = new string[2];
        var wrapIds = new string[2];
        for (int i = 0; i < 2; i++)
        {
            string clipName = NewClipNames[i], wrapName = NewWrapperNames[i];
            int anim = NewAnims[i];
            var namedClips = clips.Where(o => StringValue(Field(o.Element("record"), "name")) == clipName).ToList();
            var namedWraps = wraps.Where(o => StringValue(Field(o.Element("record"), "name")) == wrapName).ToList();
            var byAnim = wraps.Where(o => IntValue(Field(o.Element("record"), "animId")) == anim).ToList();
            if (namedClips.Count != 1 || namedWraps.Count != 1 || byAnim.Count != 1 || byAnim[0] != namedWraps[0]) return false;
            var clip = namedClips[0];
            var wrap = namedWraps[0];
            int internalId = g.AnimNames.Count - 2 + i;
            if (IntValue(Field(clip.Element("record"), "animationInternalId")) != internalId
                || StringValue(Field(clip.Element("record"), "animationName")) != clipName
                || !g.AnimNames[internalId].EndsWith(clipName + ".hkx", StringComparison.OrdinalIgnoreCase)) return false;
            var gens = Pointers(Array(wrap.Element("record"), "generators"));
            if (gens.Count != 1 || gens[0] != (string)clip.Attribute("id")) return false;
            clipIds[i] = (string)clip.Attribute("id");
            wrapIds[i] = (string)wrap.Attribute("id");
            if (g.SelectorIds.Count != 8 || g.SelectorIds[6 + i] != wrapIds[i]) return false;
        }
        Require(clipIds[0] != clipIds[1] && wrapIds[0] != wrapIds[1] && wrapIds[0] != g.BindingsId, "Unexpected sidestep XML object identity");
        return g.BoundMax >= RequiredMax;
    }

    static void RequireNoForeignTargets(Graph g)
    {
        for (int i = 0; i < 2; i++)
        {
            string clipName = NewClipNames[i], wrapName = NewWrapperNames[i];
            int anim = NewAnims[i];
            Require(!g.AnimNames.Any(n => n.EndsWith(clipName + ".hkx", StringComparison.OrdinalIgnoreCase)), $"Occupied animationNames slot {clipName}");
            foreach (var o in g.Objs.Values)
            {
                string type = TypeName(g.Doc, o);
                if (type == "hkbClipGenerator")
                    Require(StringValue(Field(o.Element("record"), "name")) != clipName, $"Occupied clip generator {clipName}");
                if (type == "CustomManualSelectorGenerator")
                {
                    Require(IntValue(Field(o.Element("record"), "animId")) != anim, $"Occupied wrapper animId {anim}");
                    Require(StringValue(Field(o.Element("record"), "name")) != wrapName, $"Occupied wrapper name {wrapName}");
                }
            }
        }
        Require(g.SelectorIds.Count == 6, "Unsupported GroundStep selector size (expected 6 entries)");
        Require(g.SelectorIds[3] == (string)g.AnchorWrapper.Attribute("id"), "GroundStep left slot moved");
    }

    static (int Start, int End) RawObject(string xml, string id)
    {
        string open = "<object id=\"" + id + "\"";
        int start = xml.IndexOf(open, StringComparison.Ordinal);
        Require(start >= 0 && xml.IndexOf(open, start + 1, StringComparison.Ordinal) < 0, $"Behavior object {id} raw block is not unique");
        int close = xml.IndexOf("</object>", start + open.Length, StringComparison.Ordinal);
        Require(close > start, $"Behavior object {id} is not closed");
        int end = close + "</object>".Length;
        Require(xml.IndexOf("<object ", start + open.Length, end - start - open.Length, StringComparison.Ordinal) < 0, "Nested behavior object is unsupported");
        return (start, end);
    }

    static (int Start, int End) RawArray(string xml, string objectId, string fieldName)
    {
        var (objStart, objEnd) = RawObject(xml, objectId);
        string marker = "<field name=\"" + fieldName + "\">";
        int field = xml.IndexOf(marker, objStart, objEnd - objStart, StringComparison.Ordinal);
        Require(field >= 0, $"Raw field {fieldName} not found in {objectId}");
        int open = xml.IndexOf("<array ", field, objEnd - field, StringComparison.Ordinal);
        Require(open >= 0, $"Raw array {fieldName} not found in {objectId}");
        int openEnd = xml.IndexOf('>', open) + 1;
        Require(openEnd > open, "Unterminated behavior array");
        requireNoNested(open + 1, openEnd);
        int close = xml.IndexOf("</array>", openEnd, objEnd - openEnd, StringComparison.Ordinal);
        Require(close >= 0, $"Raw array {fieldName} is not closed");
        return (open, close);

        void requireNoNested(int a, int b)
        {
            string tag = xml.Substring(open, openEnd - open);
            Require(!tag.Contains("</array>"), "Malformed behavior array tag");
        }
    }

    static string RawObjectText(string xml, string id)
    {
        var (s, e) = RawObject(xml, id);
        return xml.Substring(s, e - s);
    }

    static string ReplaceOnce(string text, string oldValue, string newValue)
    {
        Require(Count(text, oldValue) == 1, $"Expected exactly one '{oldValue}' in behavior template");
        return text.Replace(oldValue, newValue);
    }

    static string ReplaceExact(string text, string oldValue, string newValue, int count)
    {
        Require(Count(text, oldValue) == count, $"Expected {count} '{oldValue}' in behavior template, found {Count(text, oldValue)}");
        return text.Replace(oldValue, newValue);
    }

    static string ReplaceRegex(string text, string pattern, string replacement, int count)
    {
        var regex = new Regex(pattern, RegexOptions.CultureInvariant);
        Require(regex.Matches(text).Count == count, $"Behavior template did not match {pattern}");
        return regex.Replace(text, replacement);
    }

    static int Count(string text, string value)
    {
        int count = 0, at = 0;
        while ((at = text.IndexOf(value, at, StringComparison.Ordinal)) >= 0) { count++; at += value.Length; }
        return count;
    }

    static string EscapeAttribute(string value) => value.Replace("&", "&amp;").Replace("\"", "&quot;").Replace("<", "&lt;").Replace(">", "&gt;");

    public static byte[] Append(byte[] input)
    {
        var g = Read(input);
        if (IsApplied(g)) return input;
        RequireNoForeignTargets(g);

        int start = input.Length >= 3 && input[0] == 0xEF && input[1] == 0xBB && input[2] == 0xBF ? 3 : 0;
        string xml = StrictUtf8.GetString(input, start, input.Length - start);
        string nl = xml.Contains("\r\n", StringComparison.Ordinal) ? "\r\n" : "\n";
        var stringId = (string)g.StringData.Attribute("id");
        var selectorId = (string)g.Selector.Attribute("id");
        var graphId = (string)g.GraphData.Attribute("id");
        var anchorClipId = (string)g.AnchorClip.Attribute("id");
        var anchorWrapId = (string)g.AnchorWrapper.Attribute("id");
        var anchorWrapName = StringValue(Field(g.AnchorWrapper.Element("record"), "name"));
        var anchorClipNameValue = AnchorClip;

        int maxObject = 0;
        var allIds = new HashSet<string>(StringComparer.Ordinal);
        foreach (var el in g.Doc.Root.DescendantsAndSelf())
        {
            string id = (string)el.Attribute("id");
            if (id == null) continue;
            allIds.Add(id);
            if (el.Name.LocalName == "object" && id.StartsWith("object", StringComparison.Ordinal)
                && int.TryParse(id.AsSpan(6), out int n) && n > maxObject) maxObject = n;
        }
        Require(maxObject > 0, "No behavior object ids found");
        var newIds = Enumerable.Range(1, 4).Select(i => "object" + (maxObject + i)).ToArray();
        Require(newIds.All(id => !allIds.Contains(id)), "Generated behavior object id collides with an existing id");

        string clipRaw = RawObjectText(xml, anchorClipId);
        string wrapRaw = RawObjectText(xml, anchorWrapId);
        var newClip = new string[2];
        var newWrap = new string[2];
        for (int i = 0; i < 2; i++)
        {
            string cid = newIds[i], wid = newIds[2 + i];
            int internalId = g.AnimNames.Count + i;
            string c = ReplaceOnce(clipRaw, "id=\"" + anchorClipId + "\"", "id=\"" + cid + "\"");
            c = ReplaceExact(c, "value=\"" + anchorClipNameValue + "\"", "value=\"" + NewClipNames[i] + "\"", 2);
            c = ReplaceRegex(c, "(<field name=\"animationInternalId\"><integer value=\")" + g.AnchorInternalId + "(\"/>)",
                "${1}" + internalId + "${2}", 1);
            newClip[i] = c;

            string w = ReplaceOnce(wrapRaw, "id=\"" + anchorWrapId + "\"", "id=\"" + wid + "\"");
            w = ReplaceOnce(w, "value=\"" + anchorWrapName + "\"", "value=\"" + NewWrapperNames[i] + "\"");
            w = ReplaceRegex(w, "(<field name=\"animId\"><integer value=\")" + AnchorAnim + "(\"/>)", "${1}" + NewAnims[i] + "${2}", 1);
            w = ReplaceExact(w, "id=\"" + anchorClipId + "\"", "id=\"" + cid + "\"", 1);
            newWrap[i] = w;
        }

        var edits = new List<(int Start, int Length, string Value)>();

        // animationNames: bump count and append the two clip paths at the end.
        var (animOpen, animClose) = RawArray(xml, stringId, "animationNames");
        string animTag = xml.Substring(animOpen, xml.IndexOf('>', animOpen) + 1 - animOpen);
        var animCount = Regex.Match(animTag, "\\bcount=\"([0-9]+)\"");
        Require(animCount.Success && int.Parse(animCount.Groups[1].Value) == g.AnimNames.Count, "Raw animationNames count mismatch");
        edits.Add((animOpen + animCount.Groups[1].Index, animCount.Groups[1].Length, (g.AnimNames.Count + 2).ToString()));
        var newPaths = new string[2];
        for (int i = 0; i < 2; i++)
        {
            string suffix = ".hkx";
            string oldFile = AnchorClip + suffix;
            newPaths[i] = g.AnimNames[g.AnchorInternalId].Substring(0, g.AnimNames[g.AnchorInternalId].Length - oldFile.Length) + NewClipNames[i] + suffix;
        }
        var animItems = newPaths.Select(p => "<string value=\"" + EscapeAttribute(p) + "\"/>").ToArray();
        edits.Add((animClose, 0, JoinArrayItems(xml, animOpen, animClose, nl, animItems)));

        // GroundStep selector: bump count and append the two wrapper pointers at indexes 6 and 7.
        var (selOpen, selClose) = RawArray(xml, selectorId, "generators");
        string selTag = xml.Substring(selOpen, xml.IndexOf('>', selOpen) + 1 - selOpen);
        var selCount = Regex.Match(selTag, "\\bcount=\"([0-9]+)\"");
        Require(selCount.Success && int.Parse(selCount.Groups[1].Value) == g.SelectorIds.Count, "Raw selector count mismatch");
        edits.Add((selOpen + selCount.Groups[1].Index, selCount.Groups[1].Length, (g.SelectorIds.Count + 2).ToString()));
        var selItems = new[] { "<pointer id=\"" + newIds[2] + "\"/>", "<pointer id=\"" + newIds[3] + "\"/>" };
        edits.Add((selClose, 0, JoinArrayItems(xml, selOpen, selClose, nl, selItems)));

        // Variable 137 bound: the game rejects selector values above this integer maximum.
        if (g.BoundMax < RequiredMax)
        {
            var (graphStart, graphEnd) = RawObject(xml, graphId);
            int vbField = xml.IndexOf("<field name=\"variableBounds\">", graphStart, graphEnd - graphStart, StringComparison.Ordinal);
            Require(vbField >= 0, "Raw variableBounds field not found");
            int vbOpen = xml.IndexOf("<array ", vbField, graphEnd - vbField, StringComparison.Ordinal);
            int vbBody = xml.IndexOf('>', vbOpen) + 1;
            Require(vbOpen > vbField && vbBody > vbOpen, "Raw variableBounds array not found");
            int depth = 0, index = -1, recStart = -1, recEnd = -1;
            foreach (Match m in Regex.Matches(xml.Substring(vbBody, graphEnd - vbBody), "<record>|</record>"))
            {
                int at = vbBody + m.Index;
                if (m.Value == "<record>")
                {
                    if (depth == 0) { index++; recStart = at; }
                    depth++;
                }
                else
                {
                    Require(depth > 0, "Malformed variableBounds record nesting");
                    depth--;
                    if (depth == 0 && index == GroundJumpVar) { recEnd = at + m.Length; break; }
                }
            }
            Require(index >= GroundJumpVar && recEnd > recStart && recStart >= vbBody, "GroundJump variableBounds record not found");
            string boundRaw = xml.Substring(recStart, recEnd - recStart);
            var max = Regex.Match(boundRaw, "(<field name=\"max\">\\s*<record[^>]*>(?:\\s*<!--.*?-->)?\\s*<field name=\"value\"><integer value=\")(-?[0-9]+)(\"/>)");
            Require(max.Success && int.Parse(max.Groups[2].Value) == g.BoundMax,
                $"Raw GroundJump max bound mismatch (xml={max.Groups[2].Value}, parsed={g.BoundMax})");
            int valueAt = max.Groups[2].Index;
            string newBound = boundRaw.Substring(0, valueAt) + RequiredMax + boundRaw.Substring(valueAt + max.Groups[2].Length);
            edits.Add((recStart, boundRaw.Length, newBound));
        }

        // Append the four new objects just before the root closes.
        int rootClose = xml.LastIndexOf("</hktagfile>", StringComparison.Ordinal);
        Require(rootClose >= 0 && xml.IndexOf("</hktagfile>", rootClose + 1, StringComparison.Ordinal) < 0, "Malformed hktagfile ending");
        var blocks = new[] { newClip[0], newClip[1], newWrap[0], newWrap[1] };
        string appended = string.Concat(blocks.Select(b => "  " + b + nl));
        edits.Add((rootClose, 0, appended));

        foreach (var e in edits.OrderByDescending(e => e.Start))
            xml = xml.Remove(e.Start, e.Length).Insert(e.Start, e.Value);

        byte[] output = StrictUtf8.GetBytes(xml);
        if (start > 0) output = new byte[] { 0xEF, 0xBB, 0xBF }.Concat(output).ToArray();

        var check = Read(output);
        Require(IsApplied(check), "XML behavior verification failed: sidesteps are not reachable from GroundStep Selector");
        Require(check.Objs.Count == g.Objs.Count + 4, "XML behavior verification failed: object count");
        Require(check.AnimNames.Count == g.AnimNames.Count + 2, "XML behavior verification failed: animationNames count");
        Require(check.SelectorIds.Count == 8 && check.BoundMax == Math.Max(g.BoundMax, RequiredMax), "XML behavior verification failed: selector or bound");
        for (int i = 0; i < g.AnimNames.Count; i++) Require(check.AnimNames[i] == g.AnimNames[i], "XML behavior verification failed: existing animationNames changed");
        for (int i = 0; i < g.SelectorIds.Count; i++) Require(check.SelectorIds[i] == g.SelectorIds[i], "XML behavior verification failed: existing GroundStep entries changed");
        return output;
    }

    static string JoinArrayItems(string xml, int open, int close, string nl, string[] items)
    {
        // Keep the original indentation of the closing tag for the inserted lines.
        string indent = "";
        int at = close;
        while (at > open && (xml[at - 1] == ' ' || xml[at - 1] == '\t')) at--;
        if (at > open && xml[at - 1] == '\n') indent = xml.Substring(at, close - at);
        var sb = new StringBuilder();
        for (int i = 0; i < items.Length; i++)
        {
            if (i > 0) sb.Append(nl).Append(indent).Append("  ");
            sb.Append(items[i]);
        }
        sb.Append(nl).Append(indent);
        return sb.ToString();
    }
}
