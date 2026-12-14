using System;
using System.IO;
using System.Text;
using SoulsFormats;

// emevd_probe: 查 Sekiro 的 EMEVD（地图事件脚本）。
//
// 用法:
//   emevd_probe <emevd.dcx> <u32 value>            # 搜哪些事件/指令的参数里出现该 u32
//   emevd_probe <emevd.dcx> --event <hex|dec id>   # 打印某事件的完整指令流
//
// 注意:
// - 部分 .emevd.dcx 是 KRAK(Oodle) 压缩，需要 oo2core_*.dll 在"当前工作目录"，
//   否则 SoulsFormats 会报 NoOleFoundException。
// - 搜到的 u32 可能是 event flag id 而不是物品/技能 id，要结合参数形态判断：
//   bank=3 id=4 args=[flagType, flagId, state] 就是 SetEventFlag 形态。
static class Program
{
    static EMEVD Load(string path)
    {
        byte[] raw = File.ReadAllBytes(path);
        if (raw.Length >= 4 && raw[0] == 'D' && raw[1] == 'C' && raw[2] == 'X' && raw[3] == 0)
            raw = DCX.Decompress(raw, out _);
        return EMEVD.Read(raw);
    }

    static string Hex(byte[] a)
    {
        if (a == null || a.Length == 0) return "";
        var sb = new StringBuilder();
        for (int i = 0; i < a.Length; i += 4)
        {
            if (i + 4 <= a.Length)
                sb.Append(BitConverter.ToUInt32(a, i).ToString("x8")).Append(' ');
            else
                sb.Append(a[i].ToString("x2")).Append(' ');
        }
        return sb.ToString().Trim();
    }

    static int Main(string[] args)
    {
        if (args.Length < 2)
        {
            Console.Error.WriteLine("usage: emevd_probe <emevd.dcx> <u32 value> | --event <id>");
            return 1;
        }
        string path = args[0];
        var evd = Load(path);
        Console.WriteLine($"events={evd.Events.Count} format={evd.Format}");

        if (args[1] == "--event")
        {
            if (args.Length < 3) { Console.Error.WriteLine("need event id"); return 1; }
            long target = args[2].StartsWith("0x", StringComparison.OrdinalIgnoreCase)
                ? Convert.ToInt64(args[2], 16)
                : long.Parse(args[2]);
            foreach (var ev in evd.Events)
            {
                if (ev.ID != target) continue;
                Console.WriteLine($"event=0x{ev.ID:x} name={ev.Name ?? ""} instructions={ev.Instructions.Count}");
                for (int i = 0; i < ev.Instructions.Count; i++)
                {
                    var ins = ev.Instructions[i];
                    Console.WriteLine($"  #{i,-3} bank={ins.Bank,-3} id={ins.ID,-5} args=[{Hex(ins.ArgData)}]");
                }
                return 0;
            }
            Console.WriteLine("event not found");
            return 2;
        }

        uint value = uint.Parse(args[1]);
        int total = 0;
        foreach (var ev in evd.Events)
        {
            bool hitEvent = false;
            for (int i = 0; i < ev.Instructions.Count; i++)
            {
                var ins = ev.Instructions[i];
                var a = ins.ArgData ?? Array.Empty<byte>();
                for (int o = 0; o + 4 <= a.Length; o += 4)
                {
                    if (BitConverter.ToUInt32(a, o) != value) continue;
                    total++;
                    hitEvent = true;
                    Console.WriteLine($"event=0x{ev.ID:x} name={ev.Name ?? ""} ins#{i} bank={ins.Bank} id={ins.ID} argOff=0x{o:x} args=[{Hex(a)}]");
                    break;
                }
            }
            if (hitEvent)
            {
                Console.WriteLine($"  --- full instruction stream of event 0x{ev.ID:x} ---");
                for (int i = 0; i < ev.Instructions.Count; i++)
                {
                    var ins = ev.Instructions[i];
                    Console.WriteLine($"  #{i,-3} bank={ins.Bank,-3} id={ins.ID,-5} args=[{Hex(ins.ArgData)}]");
                }
            }
        }
        Console.WriteLine($"hits={total}");
        return 0;
    }
}
