using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Xml.Linq;

// 行为图 XML 侧身合并器（语义级，不依赖固定 object id / 二进制偏移）。
// 把左右侧身 (a000_213305/213306) 追加进任意含标准锚点的 Havok hktagfile 行为图：
//   1. hkbBehaviorGraphStringData.animationNames 追加 2 条 clip 路径
//   2. 克隆 a000_213303 clip generator -> a000_213305/213306
//   3. 克隆 animId=213303 的 CustomManualSelectorGenerator 包装器 -> 213305/213306
//   4. 绑定 variableIndex=137(Selector_GroundJumpType) 的 GroundStep selector
//      的 generators 数组追加 2 项 (index 6/7)
static class XmlMerge
{
    const int GroundJumpVar = 137; // Selector_GroundJumpType in variableNames (原版/复兴一致)
    const string AnchorClip = "a000_213303";
    const int AnchorAnim = 213303;

    public static byte[] Merge(byte[] xmlIn)
    {
        var d = XDocument.Load(new MemoryStream(xmlIn), LoadOptions.PreserveWhitespace);
        var root = d.Root;
        var objs = new Dictionary<string, XElement>();
        foreach (var o in root.Elements("object"))
        {
            var id = (string)o.Attribute("id");
            if (id != null) objs[id] = o;
        }

        string TypeName(string typeRef)
        {
            var t = d.Descendants("type").FirstOrDefault(x => (string)x.Attribute("id") == typeRef);
            if (t == null) return typeRef;
            return t.Element("name")?.Attribute("value")?.Value ?? typeRef;
        }
        int MaxId()
        {
            int max = 0;
            foreach (var k in objs.Keys)
                if (k.StartsWith("object") && int.TryParse(k.Substring(6), out var n) && n > max) max = n;
            return max;
        }
        int _next = MaxId();

        XElement Field(XElement rec, string name) => rec.Elements("field").FirstOrDefault(x => (string)x.Attribute("name") == name);

        // 1. animationNames array (in hkbBehaviorGraphStringData)
        XElement animArr = null; string animPathTpl = null;
        foreach (var o in objs.Values)
            if (TypeName((string)o.Attribute("typeid")) == "hkbBehaviorGraphStringData")
            {
                var rec = o.Element("record");
                var f = Field(rec, "animationNames");
                animArr = f?.Element("array");
                if (animArr != null)
                    animPathTpl = (string)animArr.Elements("string")
                        .FirstOrDefault(s => ((string)s.Attribute("value")).Contains(AnchorClip + ".hkx"))?.Attribute("value");
                break;
            }
        if (animArr == null || animPathTpl == null) throw new InvalidDataException("animationNames array / anchor path not found");
        int baseCount = int.Parse((string)animArr.Attribute("count"));

        // 2. clip template
        XElement clipTpl = null;
        foreach (var o in objs.Values)
            if (TypeName((string)o.Attribute("typeid")) == "hkbClipGenerator")
            {
                var nm = Field(o.Element("record"), "name")?.Element("string")?.Attribute("value")?.Value;
                if (nm == AnchorClip) { clipTpl = o; break; }
            }
        if (clipTpl == null) throw new InvalidDataException("anchor clip " + AnchorClip + " not found");

        // 3. wrapper template (CustomManualSelectorGenerator with animId == AnchorAnim)
        XElement wrapTpl = null;
        foreach (var o in objs.Values)
            if (TypeName((string)o.Attribute("typeid")) == "CustomManualSelectorGenerator")
            {
                var ai = Field(o.Element("record"), "animId")?.Element("integer")?.Attribute("value")?.Value;
                if (ai == AnchorAnim.ToString()) { wrapTpl = o; break; }
            }
        if (wrapTpl == null) throw new InvalidDataException("anchor wrapper animId " + AnchorAnim + " not found");

        // 4. GroundStep selector: walk up from the anchor wrapper. The anchor
        //    wrapper (animId==AnchorAnim) is a member of exactly one
        //    hkbManualSelectorGenerator; that is the selector we extend.
        string anchorWrapId = (string)wrapTpl.Attribute("id");
        XElement selector = null;
        foreach (var o in objs.Values)
            if (TypeName((string)o.Attribute("typeid")) == "hkbManualSelectorGenerator")
            {
                var arr = Field(o.Element("record"), "generators")?.Element("array");
                if (arr == null) continue;
                if (arr.Elements("pointer").Any(p => (string)p.Attribute("id") == anchorWrapId)) { selector = o; break; }
            }
        if (selector == null) throw new InvalidDataException("GroundStep selector containing anchor wrapper not found");
        var selGenArr = Field(selector.Element("record"), "generators")?.Element("array");

        // ---- build new objects ----
        var newObjs = new List<XElement>();
        var clipPtrs = new List<string>();
        for (int i = 0; i < 2; i++)
        {
            int anim = 213305 + i;
            // clip
            var clip = new XElement(clipTpl);
            var cid = "object" + (++_next);
            clip.Attribute("id").SetValue(cid);
            var crec = clip.Element("record");
            Field(crec, "name")?.Element("string")?.Attribute("value")?.SetValue("a000_" + anim);
            Field(crec, "animationName")?.Element("string")?.Attribute("value")?.SetValue("a000_" + anim);
            Field(crec, "animationInternalId")?.Element("integer")?.Attribute("value")?.SetValue((baseCount + i).ToString());
            clipPtrs.Add(cid);
            newObjs.Add(clip);
        }
        var wrapPtrs = new List<string>();
        for (int i = 0; i < 2; i++)
        {
            int anim = 213305 + i;
            string side = i == 0 ? "L" : "R";
            var wrap = new XElement(wrapTpl);
            var wid = "object" + (++_next);
            wrap.Attribute("id").SetValue(wid);
            var wrec = wrap.Element("record");
            Field(wrec, "name")?.Element("string")?.Attribute("value")?.SetValue("GroundStep_Ashina_" + side + "_CMSG");
            Field(wrec, "animId")?.Element("integer")?.Attribute("value")?.SetValue(anim.ToString());
            var genArr = Field(wrec, "generators")?.Element("array");
            var p = genArr?.Elements("pointer").FirstOrDefault();
            if (p == null) throw new InvalidDataException("wrapper generators pointer not found");
            p.Attribute("id").SetValue(clipPtrs[i]);
            wrapPtrs.Add(wid);
            newObjs.Add(wrap);
        }

        // ---- apply edits ----
        // animationNames += 2
        string p1 = animPathTpl.Replace(AnchorClip, "a000_213305");
        string p2 = animPathTpl.Replace(AnchorClip, "a000_213306");
        animArr.Add(new XElement("string", new XAttribute("value", p1)));
        animArr.Add(new XElement("string", new XAttribute("value", p2)));
        animArr.Attribute("count").SetValue((baseCount + 2).ToString());
        // selector generators += 2
        int selCount = int.Parse((string)selGenArr.Attribute("count"));
        selGenArr.Add(new XElement("pointer", new XAttribute("id", wrapPtrs[0])));
        selGenArr.Add(new XElement("pointer", new XAttribute("id", wrapPtrs[1])));
        selGenArr.Attribute("count").SetValue((selCount + 2).ToString());
        // append new objects
        foreach (var o in newObjs) root.Add(o);

        var ms = new MemoryStream();
        d.Save(ms, SaveOptions.None);
        return ms.ToArray();
    }

    // 验证合并结果：从 selector 追到 clip 的路径与 internalId。
    public static void Verify(byte[] xmlOut)
    {
        var d = XDocument.Load(new MemoryStream(xmlOut));
        var root = d.Root;
        var objs = new Dictionary<string, XElement>();
        foreach (var o in root.Elements("object")) objs[(string)o.Attribute("id")] = o;
        string TypeName(string typeRef)
        {
            var t = d.Descendants("type").FirstOrDefault(x => (string)x.Attribute("id") == typeRef);
            return t?.Element("name")?.Attribute("value")?.Value ?? typeRef;
        }
        XElement Field(XElement rec, string name) => rec.Elements("field").FirstOrDefault(x => (string)x.Attribute("name") == name);

        // find animationNames and map internalId->path
        int baseCount = -1; var pathAt = new Dictionary<int, string>();
        foreach (var o in objs.Values)
            if (TypeName((string)o.Attribute("typeid")) == "hkbBehaviorGraphStringData")
            {
                var arr = Field(o.Element("record"), "animationNames")?.Element("array");
                if (arr != null)
                {
                    int i = 0;
                    foreach (var s in arr.Elements("string")) { pathAt[i] = (string)s.Attribute("value"); i++; }
                    baseCount = i;
                }
                break;
            }
        // find the anchor wrapper (animId==AnchorAnim) then the selector that owns it
        XElement anchorWrap = null;
        foreach (var o in objs.Values)
            if (TypeName((string)o.Attribute("typeid")) == "CustomManualSelectorGenerator")
            {
                var ai = Field(o.Element("record"), "animId")?.Element("integer")?.Attribute("value")?.Value;
                if (ai == AnchorAnim.ToString()) { anchorWrap = o; break; }
            }
        if (anchorWrap == null) throw new InvalidDataException("verify: anchor wrapper not found");
        string anchorWrapId = (string)anchorWrap.Attribute("id");
        XElement selector = null;
        foreach (var o in objs.Values)
            if (TypeName((string)o.Attribute("typeid")) == "hkbManualSelectorGenerator")
            {
                var arr = Field(o.Element("record"), "generators")?.Element("array");
                if (arr != null && arr.Elements("pointer").Any(p => (string)p.Attribute("id") == anchorWrapId)) { selector = o; break; }
            }
        if (selector == null) throw new InvalidDataException("verify: selector not found");
        var genArr = Field(selector.Element("record"), "generators")?.Element("array");
        var ptrs = genArr.Elements("pointer").Select(p => (string)p.Attribute("id")).ToList();
        if (ptrs.Count < 8) throw new InvalidDataException("verify: expected >=8 generators, got " + ptrs.Count);
        for (int slot = 6; slot < 8; slot++)
        {
            int expect = 213305 + (slot - 6);
            var wrap = objs[ptrs[slot]];
            int anim = int.Parse((string)Field(wrap.Element("record"), "animId")?.Element("integer")?.Attribute("value")?.Value);
            if (anim != expect) throw new InvalidDataException($"verify: slot {slot} animId={anim} expect {expect}");
            var clipId = (string)Field(wrap.Element("record"), "generators")?.Element("array")?.Elements("pointer").First()?.Attribute("id");
            var clip = objs[clipId];
            int internalId = int.Parse((string)Field(clip.Element("record"), "animationInternalId")?.Element("integer")?.Attribute("value")?.Value);
            string path = pathAt[internalId];
            if (!path.EndsWith("\\a000_" + expect + ".hkx")) throw new InvalidDataException($"verify: slot {slot} bad path {path}");
        }
    }
}
