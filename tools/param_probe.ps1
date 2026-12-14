# param_probe.ps1 - Sekiro gameparam 只读探测工具
#
# 用途：不打开 Smithbox 也能快速查 param 包的"表 / 行 / 字段 / 引用"，
#       用于定位物品、技能、初始装备、掉落表等。全程只读，不写任何文件。
#
# 用法（在仓库根目录）：
#   pwsh -File .\tools\param_probe.ps1 list                       # 列出包里所有表
#   pwsh -File .\tools\param_probe.ps1 rows -Table SkillParam     # 列出某表行 id 与大小
#   pwsh -File .\tools\param_probe.ps1 show -Table SkillParam -Row 4   # 打印某行全部非零 u32
#   pwsh -File .\tools\param_probe.ps1 refs -Value 200300         # 搜哪些表引用了这个值
#   pwsh -File .\tools\param_probe.ps1 diff -Other <另一个.dcx>   # 对比两个包
#
# 参数文件默认是 Mod Engine 加载的包：
#   <Sekiro>\mods\param\gameparam\gameparam.parambnd.dcx
# 只支持 DCX 的 DFLT 压缩；遇到 ZSTD 会报错（Sekiro 的 gameparam 是 DFLT）。
#
# 字段名的权威来源：Smithbox 的 PARAM/SDT/Defs/*.xml
#   <repo>\Smithbox\Smithbox.Release\Output\Assets\PARAM\SDT\Defs\

[CmdletBinding()]
param(
    [ValidateSet('list', 'rows', 'show', 'refs', 'diff')]
    [string]$Mode = 'list',
    [string]$ParamFile = 'D:\game\steam\steamapps\common\Sekiro\mods\param\gameparam\gameparam.parambnd.dcx',
    [string]$Other,
    [string]$Table,
    [int]$Row,
    [uint32]$Value
)

$ErrorActionPreference = 'Stop'

$cs = @"
using System;
using System.IO;
using System.IO.Compression;
using System.Text;
using System.Collections.Generic;

public static class ParamProbe
{
    public static uint ReadBE(byte[] b, int o)
    { return ((uint)b[o] << 24) | ((uint)b[o+1] << 16) | ((uint)b[o+2] << 8) | b[o+3]; }

    public static byte[] Expand(byte[] file)
    {
        if (file.Length < 4 || Encoding.ASCII.GetString(file, 0, 4) != "DCX\0") return file;
        int dcs = (int)ReadBE(file, 0x08);
        int dca = (int)ReadBE(file, 0x10);
        int unc = (int)ReadBE(file, dcs + 4);
        int cmp = (int)ReadBE(file, dcs + 8);
        string type = Encoding.ASCII.GetString(file, dcs + 16, 4);
        if (type != "DFLT") throw new Exception("unsupported DCX compression: " + type);
        byte[] sub = new byte[cmp];
        Array.Copy(file, dca + 8, sub, 0, cmp);
        using (var ms = new MemoryStream(sub))
        {
            ms.Position = 2;
            using (var ds = new DeflateStream(ms, CompressionMode.Decompress))
            {
                byte[] raw = new byte[unc];
                int read = 0, n;
                while (read < unc && (n = ds.Read(raw, read, unc - read)) > 0) read += n;
                return raw;
            }
        }
    }

    public class Entry { public string Name; public int Start; public int Size; }

    public static List<Entry> Entries(byte[] b)
    {
        var list = new List<Entry>();
        int count = (int)BitConverter.ToUInt32(b, 0x0C);
        int table = (int)BitConverter.ToUInt64(b, 0x10);
        int esize = (int)BitConverter.ToUInt64(b, 0x20);
        for (int k = 0; k < count; k++)
        {
            int o = table + k * esize;
            long size = (long)BitConverter.ToUInt64(b, o + 8);
            int start = (int)BitConverter.ToUInt32(b, o + 24);
            int n = (int)BitConverter.ToUInt32(b, o + 32);
            int e = n;
            while (e < b.Length - 1 && !(b[e] == 0 && b[e + 1] == 0)) e += 2;
            string name = Encoding.Unicode.GetString(b, n, e - n);
            name = name.Substring(name.LastIndexOf('\\') + 1);
            list.Add(new Entry { Name = name, Start = start, Size = (int)size });
        }
        return list;
    }

    public static Entry Find(List<Entry> es, string name)
    {
        foreach (var e in es) if (e.Name == name) return e;
        foreach (var e in es) if (e.Name.StartsWith(name, StringComparison.OrdinalIgnoreCase)) return e;
        return null;
    }

    public class Row { public int Id; public int Off; public int Size; }

    public static List<Row> Rows(byte[] b, int start, int size)
    {
        var list = new List<Row>();
        int o = start + 0x40, end = start + size, prev = -1;
        while (o + 24 <= end)
        {
            int id = BitConverter.ToInt32(b, o);
            int off = BitConverter.ToInt32(b, o + 8);
            if (id < 0) break;
            if (off <= 0 || off >= size) break;
            if (off <= prev) break;
            list.Add(new Row { Id = id, Off = start + off, Size = 0 });
            prev = off;
            o += 24;
        }
        for (int i = 0; i < list.Count; i++)
            list[i].Size = (i + 1 < list.Count ? list[i + 1].Off : start + size) - list[i].Off;
        return list;
    }
}
"@
Add-Type -TypeDefinition $cs -ErrorAction Stop

function Read-Pack([string]$path) {
    if (-not (Test-Path $path)) { throw "param file not found: $path" }
    $bnd = [ParamProbe]::Expand([System.IO.File]::ReadAllBytes($path))
    return @{ Bnd = $bnd; Entries = [ParamProbe]::Entries($bnd) }
}

$pack = Read-Pack $ParamFile

switch ($Mode) {
    'list' {
        foreach ($e in $pack.Entries) { $e.Name }
    }
    'rows' {
        if (-not $Table) { throw 'rows 需要 -Table <表名>' }
        $e = [ParamProbe]::Find($pack.Entries, $Table)
        if (-not $e) { throw "table not found: $Table" }
        $rows = [ParamProbe]::Rows($pack.Bnd, $e.Start, $e.Size)
        "== $($e.Name) rows=$($rows.Count)"
        foreach ($r in $rows) { "id=$($r.Id) size=$($r.Size) off=0x$('{0:x}' -f $r.Off)" }
    }
    'show' {
        if (-not $Table) { throw 'show 需要 -Table <表名> 和 -Row <id>' }
        $e = [ParamProbe]::Find($pack.Entries, $Table)
        if (-not $e) { throw "table not found: $Table" }
        $r = [ParamProbe]::Rows($pack.Bnd, $e.Start, $e.Size) | Where-Object { $_.Id -eq $Row } | Select-Object -First 1
        if (-not $r) { throw "row not found: $Table id=$Row" }
        "== $($e.Name) id=$Row size=$($r.Size)"
        for ($i = 0; $i + 4 -le $r.Size; $i += 4) {
            $v = [BitConverter]::ToUInt32($pack.Bnd, $r.Off + $i)
            $s = [BitConverter]::ToSingle($pack.Bnd, $r.Off + $i)
            if ($v -ne 0) { "  +0x{0:x3} = {1}   (f32 {2})" -f $i, $v, $s }
        }
    }
    'refs' {
        if (-not $Value) { throw 'refs 需要 -Value <u32>' }
        $nb = [BitConverter]::GetBytes([uint32]$Value)
        foreach ($e in $pack.Entries) {
            $hits = 0
            $firstOff = -1
            for ($i = $e.Start; $i + 4 -le $e.Start + $e.Size; $i++) {
                if ($pack.Bnd[$i] -eq $nb[0] -and $pack.Bnd[$i+1] -eq $nb[1] -and $pack.Bnd[$i+2] -eq $nb[2] -and $pack.Bnd[$i+3] -eq $nb[3]) {
                    $hits++
                    if ($firstOff -lt 0) { $firstOff = $i - $e.Start }
                }
            }
            if ($hits -gt 0) { "  $($e.Name) x$hits first=+0x$('{0:x}' -f $firstOff)" }
        }
    }
    'diff' {
        if (-not $Other) { throw 'diff 需要 -Other <另一个.dcx>' }
        $bnd2 = [ParamProbe]::Expand([System.IO.File]::ReadAllBytes($Other))
        $entries2 = [ParamProbe]::Entries($bnd2)
        $mine = @{}
        foreach ($e in $pack.Entries) { $mine[$e.Name] = $e }
        $theirs = @{}
        foreach ($e in $entries2) { $theirs[$e.Name] = $e }
        $names = @($mine.Keys) + @($theirs.Keys) | Sort-Object -Unique
        foreach ($n in $names) {
            $a = $mine[$n]; $b = $theirs[$n]
            if (-not $a) { "only in other: $n"; continue }
            if (-not $b) { "only in this:  $n"; continue }
            if ($a.Size -ne $b.Size) { "differs: $n ($($a.Size) vs $($b.Size) bytes)"; continue }
            if ($a.Size -eq 0) { continue }
            $bytesA = New-Object byte[] $a.Size
            $bytesB = New-Object byte[] $b.Size
            [Array]::Copy($pack.Bnd, $a.Start, $bytesA, 0, $a.Size)
            [Array]::Copy($bnd2, $b.Start, $bytesB, 0, $b.Size)
            $md5 = [System.Security.Cryptography.MD5]::Create()
            $hashA = [System.BitConverter]::ToString($md5.ComputeHash($bytesA))
            $hashB = [System.BitConverter]::ToString($md5.ComputeHash($bytesB))
            if ($hashA -ne $hashB) { "differs: $n (same size, different bytes)" }
        }
    }
}
