#Requires -Version 7.2
# Build into an empty staging folder. Never overwrite the source mod.
param(
    [Parameter(Mandatory)][string]$Mods,
    [Parameter(Mandatory)][string]$OutputDir,
    [string]$LibraryDir = "$PSScriptRoot/../../tools.must-gitignore/3-DSA 4.9.9",
    [string]$Defs = "$PSScriptRoot/../../Smithbox/src/Smithbox.Data/Assets/PARAM/SDT/Defs"
)
$ErrorActionPreference = 'Stop'
$Mods = (Resolve-Path -LiteralPath $Mods).Path
$OutputDir = [IO.Path]::GetFullPath($OutputDir)
if (Test-Path -LiteralPath $OutputDir) { throw 'Choose a new staging folder' }
$LibraryDir = (Resolve-Path -LiteralPath $LibraryDir).Path
$env:PATH = "$LibraryDir;$env:PATH"
[Text.Encoding]::RegisterProvider([Text.CodePagesEncodingProvider]::Instance)
Add-Type -LiteralPath "$LibraryDir/SoulsFormats.dll"
$raw = [SoulsFormats.DCX+Type]::None
$files = @{}
function Assert-Bytes([byte[]]$Expected, [byte[]]$Actual, $Label) {
    if (![Linq.Enumerable]::SequenceEqual($Expected, $Actual)) { throw "Round trip failed: $Label" }
}
function Add-Binder($Path, $Binder) {
    $bytes = $Binder.Write($Binder.Compression)
    $check = [SoulsFormats.BND4]::Read($bytes)
    Assert-Bytes ($Binder.Write($raw)) ($check.Write($raw)) $Path
    $files[$Path] = $bytes
}
function Copy-ParamRow($Table, $SourceId, $NewId) {
    if (!$Table[$SourceId] -or $Table[$NewId]) { throw "Missing template $SourceId or occupied ID $NewId" }
    $row = [SoulsFormats.PARAM+Row]::new($NewId, '', $Table.AppliedParamdef)
    for ($i=0; $i -lt $row.Cells.Count; $i++) {
        $row.Cells[$i].Value = $Table[$SourceId].Cells[$i].Value
    }
    $index = 0
    while ($index -lt $Table.Rows.Count -and $Table.Rows[$index].ID -lt $NewId) { $index++ }
    $Table.Rows.Insert($index, $row)
    return $row
}
$ids = @(675000,676000)
$skills = @(680,690)
$path = 'param/gameparam/gameparam.parambnd.dcx'
$b = [SoulsFormats.BND4]::Read("$Mods/$path")
foreach ($name in 'SkillParam','EquipParamWeapon') {
    $file = $b.Files | Where-Object Name -like "*\$name.param"
    $p = [SoulsFormats.PARAM]::Read($file.Bytes)
    $def = [SoulsFormats.PARAMDEF]::XmlDeserialize("$Defs/$name.xml")
    $p.ApplyParamdef($def)
    $before = $p.Write()
    if ($name -eq 'SkillParam') {
        if ($p[670]['virtualWeaponId'].Value -ne 674000 -or $p[670]['menuPageNo'].Value -ne -1) { throw 'Unsupported skill layout' }
        foreach ($existing in $p.Rows) {
            if ($existing['virtualWeaponId'].Value -in $ids) { throw 'Skill display ID in use' }
        }
        $newIds = $skills
        foreach ($i in 0,1) {
            $row = Copy-ParamRow $p 670 $skills[$i]
            $row['virtualWeaponId'].Value = $ids[$i]
            # Only a virtual menu weapon. Never award an equippable combat art.
            $row['acquireWeaponId'].Value = -1
        }
    } else {
        if ($p[674000]['weaponCategory'].Value -ne 1 -or $p[9901] -or $p[9902]) { throw 'Weapon category or binding ID conflict' }
        $newIds = $ids
        foreach ($i in 0,1) {
            $row = Copy-ParamRow $p 674000 $ids[$i]
            $row['sortId'].Value = 6170 + 10*$i
            $row['iconId'].Value = $p[411000]['iconId'].Value
            $row['actionUnlockParamId'].Value = -1
            foreach ($field in 'resourceItemA','isNoticeDialog','isNoticeLog') { $row[$field].Value = 0 }
        }
    }
    $file.Bytes = $p.Write()
    $check = [SoulsFormats.PARAM]::Read($file.Bytes)
    $check.ApplyParamdef($def)
    Assert-Bytes $file.Bytes ($check.Write()) $name
    foreach ($id in $newIds) {
        if (!$check.Rows.Remove($check[$id])) { throw "Missing row $id" }
    }
    Assert-Bytes $before ($check.Write()) "$name original rows"
}
Add-Binder $path $b

# Same ownership check / skip / GrantSkill sequence as Resurrection event 16161681.
function Add-Instruction($Target, [int]$Bank, [int]$Index, [int[]]$Words) {
    $data = [byte[]]::new($Words.Length * 4)
    [Buffer]::BlockCopy($Words, 0, $data, 0, $data.Length)
    $Target.Instructions.Add([SoulsFormats.EMEVD+Instruction]::new($Bank, $Index, $data))
}
$eventId = 16161981
foreach ($file in Get-ChildItem -LiteralPath "$Mods/event" -Filter '*.emevd.dcx') {
    if (([SoulsFormats.EMEVD]::Read($file.FullName)).Events.ID -contains $eventId) { throw "Event ID in use in $file" }
}
$path = 'event/common.emevd.dcx'
$c = [SoulsFormats.EMEVD]::Read("$Mods/$path")
if ($c.Events[0].ID -ne 0 -or $c.Events[0].Instructions[-1].Bank -ne 2000) { throw 'Unsupported constructor' }
$before = $c.Write($raw)
$grant = [SoulsFormats.EMEVD+Event]::new($eventId, 'Default')
# The common constructor starts afresh on load. With the book, skip the
# six cleanup instructions. Otherwise remove only owned virtual weapons.
Add-Instruction $grant 3 4 @(0x0303,2922,1)
Add-Instruction $grant 1000 1 @(0x030106)
foreach ($i in 0,1) {
    $group = 4 + $i
    Add-Instruction $grant 3 4 @($group,$ids[$i],1)
    Add-Instruction $grant 1000 1 @((1 + ($group -shl 16)))
    Add-Instruction $grant 2003 24 @(0,$ids[$i],1)
}
# MAIN waits until the current character owns the Ashina Esoteric Text.
Add-Instruction $grant 3 4 @(0x0300,2922,1)
foreach ($i in 0,1) {
    $group = 1 + $i
    Add-Instruction $grant 3 4 @($group,$ids[$i],1)
    Add-Instruction $grant 1000 1 @((0x101 + ($group -shl 16)))
    Add-Instruction $grant 2003 91 @($skills[$i])
}
# A lost book also invalidates both skills during the same session.
Add-Instruction $grant 3 4 @(0x0300,2922,0)
Add-Instruction $grant 1000 4 @(1)
$c.Events.Add($grant)
Add-Instruction $c.Events[0] 2000 0 @(0,$eventId,0)
$files[$path] = $c.Write($c.Compression)
$check = [SoulsFormats.EMEVD]::Read($files[$path])
Assert-Bytes ($c.Write($raw)) ($check.Write($raw)) $path
$check.Events.RemoveAt($check.Events.Count-1)
$init = $check.Events[0].Instructions
$init.RemoveAt($init.Count-1)
Assert-Bytes $before ($check.Write($raw)) 'original events'

foreach ($lang in 'zhocn','engus','jpnjp','thath','zhotw') {
    $path = "msg/$lang/item.msgbnd.dcx"
    if (!(Test-Path -LiteralPath "$Mods/$path")) { continue }
    $b = [SoulsFormats.BND4]::Read("$Mods/$path")
    foreach ($table in 11,21,25) {
        $file = $b.Files | Where-Object ID -eq $table
        $t = [SoulsFormats.FMG]::Read($file.Bytes)
        $before = $t.Write()
        foreach ($i in 0,1) {
            if ($t.Entries.ID -contains $ids[$i]) { throw "Text ID conflict in $path" }
            $side = @('左','右')[$i]
            $title = "苇名流·${side}侧身"
            $body = "向${side}侧身，锁定时面向敌人。`n`n选中此招式，按 F 设置组合键。`n无需装备，不消耗纸人。"
            if ($lang -eq 'zhotw') {
                $title = "葦名流·${side}側身"
                $body = "向${side}側身，鎖定時面向敵人。`n`n選中此招式，按 F 設定組合鍵。`n無需裝備，不消耗紙人。"
            } elseif ($lang -eq 'jpnjp') {
                $title = "葦名流・${side}身躱し"
                $body = "${side}に身を躱す。`nF キーで操作を設定する。`n装備不要。形代を消費しない。"
            } elseif ($lang -eq 'thath') {
                $side = @('ซ้าย','ขวา')[$i]
                $title = "อาชินะ · หลบไปทาง$side"
                $body = "ก้าวหลบไปทาง$side`nกด F เพื่อตั้งค่าปุ่ม`nไม่ต้องสวมใส่และไม่ใช้ตราสัญลักษณ์วิญญาณ"
            } elseif ($lang -eq 'engus') {
                $side = @('Left','Right')[$i]
                $title = "Ashina $side Sidestep"
                $body = "Step to the $($side.ToLower()) while facing a locked target.`n`nPress F here to bind a combination.`nRequires no slot or Spirit Emblems."
            }
            $t[$ids[$i]] = if ($table -eq 11) { $title } else { $body }
        }
        $file.Bytes = $t.Write()
        $check = [SoulsFormats.FMG]::Read($file.Bytes)
        foreach ($id in $ids) {
            if (!$check[$id] -or $check[$id] -cne $t[$id]) { throw "Missing text $id" }
            $check.Entries.RemoveAll([Predicate[SoulsFormats.FMG+Entry]]{param($entry) $entry.ID -eq $id}) | Out-Null
        }
        Assert-Bytes $before ($check.Write()) "$path original text"
    }
    Add-Binder $path $b
}
if ($files.Count -le 2) { throw 'No supported item message files found' }
$files['event/bi-ashina-book.flag'] = [Text.Encoding]::ASCII.GetBytes('2922')
foreach ($path in $files.Keys) {
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName("$OutputDir/$path")) | Out-Null
    [IO.File]::WriteAllBytes("$OutputDir/$path", $files[$path])
    Write-Output "Verified $path"
}
