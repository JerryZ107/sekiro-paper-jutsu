#Requires -Version 7.2
# Build into an empty staging folder. Never overwrite the source mod.
param(
    [Parameter(Mandatory)][string]$Mods,
    [Parameter(Mandatory)][string]$OutputDir,
    [string]$Game,
    [string]$Stage,
    [string]$Mapping,
    [string]$EventDir = "$Mods/event",
    [string]$LibraryDir = "$PSScriptRoot/../../tools.must-gitignore/3-DSA 4.9.9",
    [string]$Defs = "$PSScriptRoot/../../Smithbox/src/Smithbox.Data/Assets/PARAM/SDT/Defs"
)
$ErrorActionPreference = 'Stop'
$Mods = [IO.Path]::GetFullPath($Mods)
$OutputDir = [IO.Path]::GetFullPath($OutputDir)
if (Test-Path -LiteralPath $OutputDir) { throw 'Choose a new staging folder' }
$LibraryDir = (Resolve-Path -LiteralPath $LibraryDir).Path
$env:PATH = "$LibraryDir;$Game;$env:PATH"
[Text.Encoding]::RegisterProvider([Text.CodePagesEncodingProvider]::Instance)
Add-Type -LiteralPath "$LibraryDir/SoulsFormats.dll"
$raw = [SoulsFormats.DCX+Type]::None
$files = @{}
$originals = @{}
function Read-Resource($Path) {
    $source = "$Mods/$Path"
    if (Test-Path -LiteralPath $source) {
        $originals[$Path] = [IO.File]::ReadAllBytes($source)
        return ,$originals[$Path]
    }
    if (!$Game) { throw "Missing base resource: $Path" }
    return ,([IO.File]::ReadAllBytes("$Game/$Path"))
}
function Assert-Bytes([byte[]]$Expected, [byte[]]$Actual, $Label) {
    if (![Linq.Enumerable]::SequenceEqual($Expected, $Actual)) { throw "Round trip failed: $Label" }
}
function Add-Binder($Path, $Binder) {
    $bytes = $Binder.Write([SoulsFormats.DCX+Type]::DCX_DFLT_11000_44_9)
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
# The first two entries are the sidesteps. The remaining three are passive
# display rows. Reuse only the requested icons, never the donor bonuses.
$ids = @(675000,676000,660900,661000,661100)
$skills = @(680,690,606,607,608)
$icons = @(411000,411000,650000,660200,660800)
$sort = @(6170,6180,8240,8250,8260)
$path = 'param/gameparam/gameparam.parambnd.dcx'
$b = [SoulsFormats.BND4]::Read((Read-Resource $path))
$previousDescriptions = @{
    660900 = @('受到重创时，消耗普通纸人抵消部分伤害。纸人不足时，减伤效果随之降低。', "受到重创时`n可消耗一定数量的纸人抵消部分伤害`n`n于鬼佛处祈祷`n体质特殊之人可视其聚拢周身残魄`n佛前施财，残魄便会附身`n`n天色渐晚`n鬼佛也会愈发贪婪", "受到重创时`n消耗一定数量的纸人`n抵消部分伤害的常时效果`n`n于鬼佛处祈祷`n体质特殊之人可视其聚拢周身残魄`n佛前施财，残魄便会附身`n`n天色渐晚`n鬼佛也会愈发贪婪")
    661000 = @('忍杀敌人时，获得纸人。持有数已达上限时无法再获得。', "此为忍杀常时效果`n受戮者之残魄将化为纸人`n`n纸人是留恋现世的幻影`n故罪孽深重之人会附有更多纸人")
    661100 = @('连续完美弹反可逐层减轻躯干负担。弹反失误或间隔过久，心流便会中断。', "成功弹开后的数秒内`n减轻躯干伤害的可累积之常时效果`n`n狼面对飞渡浮舟时领悟之心术`n即使与强者决斗`n一招一式皆有迹可循")
}
$passiveText = @{
    zhocn = @(
        @('纸人替伤', "受到重创时`n消耗一定数量的纸人`n抵消部分伤害的常时效果`n`n于鬼佛处祈祷`n体质特殊之人可见其聚拢残魄`n佛前施财，残魄便会附身`n`n天色渐晚`n鬼佛也会愈发贪婪"),
        @('夺魄', "忍杀成功时`n获取纸人的常时效果`n`n纸人是留恋现世的幻影`n故罪孽深重之人会附有更多纸人`n`n杀戮无数的忍者`n身上将背负恶业活下去"),
        @('心流', "成功弹开后的数秒内`n减轻躯干伤害的常时效果`n一旦失手，心流便会中断`n`n此为狼面对飞渡浮舟时领悟之心术`n纵使与强者决斗`n一招一式皆有迹可循")
    )
    zhotw = @(
        @('紙人替傷','受到重創時，消耗普通紙人抵消部分傷害。紙人不足時，減傷效果隨之降低。'),
        @('奪魄','忍殺敵人時，獲得紙人。持有數已達上限時無法再獲得。'),
        @('心流','連續完美彈反可逐層減輕軀幹負擔。彈反失誤或間隔過久，心流便會中斷。')
    )
    engus = @(
        @('Paper Ward','Spend ordinary Spirit Emblems to soften heavy blows. Fewer available emblems reduce the protection.'),
        @('Soul Reap','Recover Spirit Emblems on a Deathblow, up to the carrying limit.'),
        @('Flow','Consecutive perfect deflections reduce Posture damage. A missed deflection or a long pause breaks Flow.')
    )
    jpnjp = @(
        @('形代の身代わり','大きなダメージを受ける時、通常の形代を消費し、ダメージを軽減する。'),
        @('奪魄','忍殺により形代を所持上限まで回復できる。'),
        @('心流','弾くたびに体幹への負担が減る。弾き損ねるか、間が空くと途切れる。')
    )
    thath = @(
        @('ยันต์รับเคราะห์','ใช้ตราสัญลักษณ์วิญญาณเพื่อลดความเสียหายจากการโจมตีหนัก'),
        @('ชิงวิญญาณ','ฟื้นตราสัญลักษณ์วิญญาณเมื่อสังหารด้วยการปลิดชีพ ไม่เกินจำนวนสูงสุด'),
        @('จิตลื่นไหล','การปัดป้องต่อเนื่องจะลดความเสียหายต่อเกจท่าทาง')
    )
}
function Get-SkillText($lang,$table,$i) {
    if ($i -ge 2) {
        $title,$body = $passiveText[$lang][$i-2]
    } else {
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
    }
    $text = if ($table -eq 11) { $title } else { $body }
    return $text
}
# Resolve a single display ID across all language bundles and PARAM references
# before modifying any of them. Keep internal key-binding UIDs out of PARAM.
$messages = @{}
foreach ($lang in $passiveText.Keys) {
    $resource = "msg/$lang/item.msgbnd.dcx"
    if (!(Test-Path -LiteralPath "$Mods/$resource") -and !(Test-Path -LiteralPath "$Game/$resource")) { continue }
    $bundle = [SoulsFormats.BND4]::Read((Read-Resource $resource))
    foreach ($table in 11,21,25) {
        $entry = $bundle.Files | Where-Object ID -eq $table
        foreach ($line in [SoulsFormats.FMG]::Read($entry.Bytes).Entries) {
            $key = [int]$line.ID
            $messages[$key] += @(@{lang=$lang; table=$table; text=$line.Text})
        }
    }
}
function Read-Table($name) {
    $member = $b.Files | Where-Object Name -like "*\$name.param"
    $table = [SoulsFormats.PARAM]::Read($member.Bytes)
    $table.ApplyParamdef([SoulsFormats.PARAMDEF]::XmlDeserialize("$Defs/$name.xml"))
    return $table
}
$skillRows = Read-Table SkillParam
$weapons = Read-Table EquipParamWeapon
$references = @{}
foreach ($row in $skillRows.Rows) {
    $references[[int]$row['virtualWeaponId'].Value] += @($row.ID)
}
function Matches-Row($row,$template,$overrides) {
    if (!$row) { return $true }
    foreach ($cell in $template.Cells) {
        $field = $cell.Def.InternalName
        $want = if ($overrides.ContainsKey($field)) { $overrides[$field] } else { $cell.Value }
        if (![Collections.StructuralComparisons]::StructuralEqualityComparer.Equals($row[$field].Value,$cell.Value) -and
            !$overrides.ContainsKey($field)) { return $false }
        if ($overrides.ContainsKey($field) -and $row[$field].Value -ne $want) { return $false }
    }
    return $true
}
$defaults = $ids.Clone()
$preferred = if ($Mapping -and (Test-Path -LiteralPath $Mapping)) {
    Get-Content -LiteralPath $Mapping -Raw | ConvertFrom-Json
}
foreach ($i in 0..4) {
    $donor = if ($i -lt 2) {674000} else {660300}
    $fields = @{sortId=$sort[$i]; iconId=$weapons[$icons[$i]]['iconId'].Value
        actionUnlockParamId=([int]($i -ge 2)-1); resourceItemA=0
        isNoticeDialog=[int]($i -eq 4); isNoticeLog=[int]($i -eq 4)}
    $candidate = if ($preferred) { [int]$preferred.display[$i] } else { $ids[$i] }
    for ($n=0; ; $n++) {
        if ($n -gt 500) { throw "No free display ID for $i" }
        $ok = Matches-Row $weapons[$candidate] $weapons[$donor] $fields
        foreach ($msg in $messages[$candidate]) {
            if ($msg.text -cne (Get-SkillText $msg.lang $msg.table $i) -and
                !($msg.lang -eq 'zhocn' -and $msg.table -ne 11 -and $previousDescriptions[$defaults[$i]] -ccontains $msg.text)) {
                $ok = $false
            }
        }
        $template = if ($i -lt 2) {670} else {605}
        $skillFields = @{virtualWeaponId=$candidate; acquireWeaponId=-1}
        if ($i -ge 2) { $skillFields += @{spEffect1=-1; spEffect2=-1; spEffect3=-1} }
        $refs = $references[$candidate]
        if ($refs.Count -gt 1 -or ($refs.Count -and !(Matches-Row $skillRows[$refs[0]] $skillRows[$template] $skillFields))) { $ok=$false }
        if ($ok) { break }
        $candidate = 680000 + 100 * ($i + 5*$n)
    }
    $ids[$i] = $candidate
    $skill = if ($refs.Count) { $refs[0] } elseif ($preferred) { [int]$preferred.skills[$i] } else { $skills[$i] }
    for ($n=0; $skillRows[$skill] -and !$refs.Count; $n++) {
        if ($n -gt 6000) { throw "No free skill ID for $i" }
        $skill = 1000 + $i + 5*$n
    }
    $skills[$i] = $skill
}
$dirty = $false
foreach ($name in 'SkillParam','EquipParamWeapon') {
    $file = $b.Files | Where-Object Name -like "*\$name.param"
    $p = [SoulsFormats.PARAM]::Read($file.Bytes)
    $def = [SoulsFormats.PARAMDEF]::XmlDeserialize("$Defs/$name.xml")
    $p.ApplyParamdef($def)
    $before = $p.Write()
    $added = @()
    if ($name -eq 'SkillParam') {
        if ($p[670]['virtualWeaponId'].Value -ne 674000 -or $p[670]['menuPageNo'].Value -ne -1) { throw 'Unsupported skill layout' }
        if ($p[660]['virtualWeaponId'].Value -ne 673000 -or $p[660]['acquireWeaponId'].Value -ne 6100) { throw 'Unexpected One Mind skill' }
        if ($p[605]['virtualWeaponId'].Value -ne 660300 -or $p[605]['menuPageNo'].Value -ne -1) { throw 'Unsupported passive layout' }
        foreach ($existing in $p.Rows) {
            if ($existing.ID -in $skills) { continue }
            if ($existing['virtualWeaponId'].Value -in $ids) { throw 'Skill display ID in use' }
        }
        foreach ($i in 0..4) {
            $existing = $p[$skills[$i]]
            if ($existing) {
                if ($existing['virtualWeaponId'].Value -ne $ids[$i] -or $existing['acquireWeaponId'].Value -ne -1) { throw "Skill conflict $($skills[$i])" }
                if ($i -ge 2 -and ($existing['menuPageNo'].Value -ne -1 -or $existing['spEffect1'].Value -ne -1 -or
                    $existing['spEffect2'].Value -ne -1 -or $existing['spEffect3'].Value -ne -1)) { throw "Passive conflict $($skills[$i])" }
                continue
            }
            $added += $skills[$i]
            $template = if ($i -lt 2) { 670 } else { 605 }
            $row = Copy-ParamRow $p $template $skills[$i]
            if ($i -ge 2) {
                foreach ($field in 'spEffect1','spEffect2','spEffect3') { $row[$field].Value = -1 }
            }
            $row['virtualWeaponId'].Value = $ids[$i]
            # Only a virtual menu weapon. Never award an equippable combat art.
            $row['acquireWeaponId'].Value = -1
        }
    } else {
        if ($p[674000]['weaponCategory'].Value -ne 1) { throw 'Weapon category conflict' }
        foreach ($i in 0..4) {
            $category = if ($i -lt 2) { 1 } else { 3 }
            $unlock = if ($i -lt 2) { -1 } else { 0 }
            $existing = $p[$ids[$i]]
            if ($existing) {
                if ($existing['weaponCategory'].Value -ne $category -or $existing['sortId'].Value -ne $sort[$i] -or $existing['actionUnlockParamId'].Value -ne $unlock) { throw "Weapon conflict $($ids[$i])" }
                continue
            }
            $added += $ids[$i]
            $template = if ($i -lt 2) { 674000 } else { 660300 }
            if ($p[$template]['weaponCategory'].Value -ne $category) { throw "Invalid template $template" }
            $row = Copy-ParamRow $p $template $ids[$i]
            $row['sortId'].Value = $sort[$i]
            $row['iconId'].Value = $p[$icons[$i]]['iconId'].Value
            $row['actionUnlockParamId'].Value = $unlock
            $row['resourceItemA'].Value = 0
            # Only Flow needs a notice alongside Bloodsmoke.
            foreach ($field in 'isNoticeDialog','isNoticeLog') { $row[$field].Value = [int]($i -eq 4) }
        }
    }
    if (!$added.Count) { continue }
    $dirty = $true
    $file.Bytes = $p.Write()
    $check = [SoulsFormats.PARAM]::Read($file.Bytes)
    $check.ApplyParamdef($def)
    Assert-Bytes $file.Bytes ($check.Write()) $name
    foreach ($id in $added) {
        if (!$check.Rows.Remove($check[$id])) { throw "Missing row $id" }
    }
    Assert-Bytes $before ($check.Write()) "$name original rows"
}
if ($dirty) { Add-Binder $path $b }

# Same ownership check / skip / GrantSkill sequence as Resurrection event 16161681.
function Add-Instruction($Target, [int]$Bank, [int]$Index, [int[]]$Words) {
    $data = [byte[]]::new($Words.Length * 4)
    [Buffer]::BlockCopy($Words, 0, $data, 0, $data.Length)
    $Target.Instructions.Add([SoulsFormats.EMEVD+Instruction]::new($Bank, $Index, $data))
}
$path = 'event/common.emevd.dcx'
$c = [SoulsFormats.EMEVD]::Read((Read-Resource $path))
$boot = $c.Events[0]
if ($boot.ID -ne 0 -or $boot.Instructions[-1].Bank -ne 2000) { throw 'Unsupported constructor' }
function Event-Signature($Event) {
    if ($Event.Parameters.Count -or $Event.Name -or $Event.RestBehavior -ne 'Default') { throw "Custom event $($Event.ID)" }
    $sig = ($Event.Instructions | ForEach-Object {
        if ($null -ne $_.Layer) { throw 'Custom event layer' }
        "$($_.Bank).$($_.ID)." + [Convert]::ToHexString($_.ArgData)
    }) -join ':'
    [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::ASCII.GetBytes($sig)))
}
$steps = [SoulsFormats.EMEVD+Event]::new(16161981, 'Default')
Add-Instruction $steps 3 4 @(0x0300,2922,1)
foreach ($i in 0,1) {
    $group = 1 + $i
    Add-Instruction $steps 3 4 @($group,$ids[$i],1)
    Add-Instruction $steps 1000 1 @((0x101 + ($group -shl 16)))
    Add-Instruction $steps 2003 91 @($skills[$i])
}

# Independent MAIN wait: the second book may be acquired first.
$mind = [SoulsFormats.EMEVD+Event]::new(16161982, 'Default')
Add-Instruction $mind 3 4 @(0x0300,2924,1)
# Existing virtual skill, usable art, or vanilla reward handled by event 450.
Add-Instruction $mind 3 4 @(1,673000,1)
Add-Instruction $mind 1000 1 @(0x010105)
Add-Instruction $mind 3 4 @(2,6100,1)
Add-Instruction $mind 1000 1 @(0x020103)
Add-Instruction $mind 3 4 @(0x0303,2462,1)
Add-Instruction $mind 1000 1 @(0x030101)
Add-Instruction $mind 2003 91 @(660)

# Grant the starting passives independently of either book. MAIN then
# waits for Bloodsmoke Ninjutsu (Goods 2100, lot 2080), including old saves.
$passives = [SoulsFormats.EMEVD+Event]::new(16161983, 'Default')
foreach ($i in 2..4) {
    if ($i -eq 4) { Add-Instruction $passives 3 4 @(0x0300,2100,1) }
    $group = $i - 1
    Add-Instruction $passives 3 4 @($group,$ids[$i],1)
    Add-Instruction $passives 1000 1 @((0x101 + ($group -shl 16)))
    Add-Instruction $passives 2003 91 @($skills[$i])
}

# Resurrection awards these vanilla unlock lots in its alternate boss maps.
# Use the story memory OR its consumed remnant, independently for each boss.
$grants = @($steps,$mind,$passives)
$lots = [SoulsFormats.PARAM]::Read(($b.Files | Where-Object Name -like '*\ItemLotParam.param').Bytes)
$lots.ApplyParamdef([SoulsFormats.PARAMDEF]::XmlDeserialize("$Defs/ItemLotParam.xml"))
foreach ($i in 0..2) {
    # Genichiro, Father (Hirata), Sword Saint
    $memory = @(5202,5207,5211)[$i]
    $key = 12000 + 10 * $i
    $lotId = 5800 + 10 * $i
    $lot = $lots[$lotId]
    if (!$lot -or $lot['lotItemId01'].Value -ne $key -or $lot['lotItemCategory01'].Value -ne 0x40000000 -or
        $lot['lotItemNum01'].Value -ne 1 -or $lot['getItemFlagId'].Value -ne (50003470 + $i) -or $lots[($lotId + 1)]) {
        throw "Inner boss unlock lot conflict $lotId"
    }
    foreach ($slot in 1..8) {
        if ($lot[('lotItemBasePoint{0:D2}' -f $slot)].Value -ne (1000 * [int]($slot -eq 1))) {
            throw "Inner boss unlock weight conflict $lotId"
        }
    }
    $unlock = [SoulsFormats.EMEVD+Event]::new((16161984 + $i), 'Default')
    Add-Instruction $unlock 3 4 @(0x03ff,$memory,1)
    Add-Instruction $unlock 3 4 @(0x03ff,($memory + 100),1)
    Add-Instruction $unlock 0 0 @(0xff0100) # MAIN waits on OR_01
    Add-Instruction $unlock 3 4 @(0x0301,$key,1)
    Add-Instruction $unlock 1000 1 @(0x010101) # skip if already unlocked
    Add-Instruction $unlock 2003 4 @($lotId)
    $grants += $unlock
}
foreach ($file in Get-ChildItem -LiteralPath $EventDir -Filter '*.emevd.dcx' -ErrorAction SilentlyContinue) {
    if ($file.Name -eq 'common.emevd.dcx') { continue }
    $events = [SoulsFormats.EMEVD]::Read($file.FullName).Events
    foreach ($grant in $grants) {
        if ($events.ID -contains $grant.ID) { throw "Event conflict $($grant.ID) in $file" }
    }
}
$changed = $false
foreach ($grant in $grants) {
    $id = [int]$grant.ID
    $found = @($c.Events | Where-Object ID -eq $id)
    $calls = @($boot.Instructions | Where-Object {
        $_.Bank -eq 2000 -and $_.ID -eq 0 -and $_.ArgData.Length -ge 8 -and [BitConverter]::ToInt32($_.ArgData,4) -eq $id
    })
    if ($found.Count -gt 1 -or $calls.Count -gt 1 -or ($calls.Count -and (!$found.Count -or
        [Convert]::ToHexString($calls[0].ArgData) -ne ('00000000'+[Convert]::ToHexString([BitConverter]::GetBytes($id))+'00000000')))) {
        throw "Constructor conflict $id"
    }
    if (!$found.Count) {
        $c.Events.Add($grant)
        $changed = $true
    } else {
        $sig = Event-Signature $found[0]
        if ($sig -ne (Event-Signature $grant)) {
            # Only migrate our exact former remove/regrant loop.
            if ($id -ne 16161981 -or $sig -ne '74B64B21AEC3ACB9C31DC6E50A8757A0EBD85D181E9C807EA8A3B9F89AA8C090') {
                throw "Event ID conflict $id"
            }
            $c.Events[$c.Events.IndexOf($found[0])] = $grant
            $changed = $true
        }
    }
    if (!$calls.Count) {
        Add-Instruction $boot 2000 0 @(0,$id,0)
        $changed = $true
    }
}
if ($changed) {
    $files[$path] = $c.Write([SoulsFormats.DCX+Type]::DCX_DFLT_11000_44_9)
    $check = [SoulsFormats.EMEVD]::Read($files[$path])
    Assert-Bytes ($c.Write($raw)) ($check.Write($raw)) $path
}
foreach ($lang in 'zhocn','engus','jpnjp','thath','zhotw') {
    $path = "msg/$lang/item.msgbnd.dcx"
    if (!(Test-Path -LiteralPath "$Mods/$path") -and (!$Game -or !(Test-Path -LiteralPath "$Game/$path"))) { continue }
    $dirty = $false
    $b = [SoulsFormats.BND4]::Read((Read-Resource $path))
    foreach ($table in 11,21,25) {
        $file = $b.Files | Where-Object ID -eq $table
        $t = [SoulsFormats.FMG]::Read($file.Bytes)
        $before = $t.Write()
        $added = @()
        $replaced = @{}
        foreach ($i in 0..4) {
            $text = Get-SkillText $lang $table $i
            if ($t.Entries.ID -contains $ids[$i]) {
                $id = $ids[$i]
                if ($t[$id] -ceq $text) { continue }
                if ($lang -ne 'zhocn' -or $table -eq 11 -or !$previousDescriptions.ContainsKey($defaults[$i]) -or
                    $previousDescriptions[$defaults[$i]] -cnotcontains $t[$id]) { throw "Text ID conflict in $path ($table, $id)" }
                $replaced[$id] = $t[$id]
                $t[$id] = $text
                continue
            }
            $added += $ids[$i]
            $t[$ids[$i]] = $text
        }
        if (!$added.Count -and !$replaced.Count) { continue }
        $dirty = $true
        $file.Bytes = $t.Write()
        $check = [SoulsFormats.FMG]::Read($file.Bytes)
        foreach ($id in $replaced.Keys) {
            if ($check[$id] -cne $t[$id]) { throw "Incorrect replacement $id" }
            $check[$id] = $replaced[$id]
        }
        foreach ($id in $added) {
            if (!$check[$id] -or $check[$id] -cne $t[$id]) { throw "Missing text $id" }
            $check.Entries.RemoveAll([Predicate[SoulsFormats.FMG+Entry]]{param($entry) $entry.ID -eq $id}) | Out-Null
        }
        Assert-Bytes $before ($check.Write()) "$path original text"
    }
    if ($dirty) { Add-Binder $path $b }
}
# Legacy native installs share the same pending PARAM and rollback as skill edits.
if ($Stage -and (Test-Path -LiteralPath "$Stage/paper.ps1") -and (Test-Path -LiteralPath "$Game/battle_instinct.cfg")) {
    $param = 'param/gameparam/gameparam.parambnd.dcx'
    $inputBytes = if ($files.ContainsKey($param)) { ,$files[$param] } else { ,$originals[$param] }
    if (!$inputBytes) { throw "Missing staged PARAM" }
    $pending = "$Stage/paper.dcx"
    [IO.File]::WriteAllBytes($pending,$inputBytes)
    & "$Stage/paper.ps1" -Auto -Apply -Lang zh -ParamFile $pending -CfgFile "$Game/battle_instinct.cfg"
    $outputBytes = [IO.File]::ReadAllBytes($pending)
    if (![Linq.Enumerable]::SequenceEqual($inputBytes,$outputBytes)) { $files[$param]=$outputBytes }
    [IO.File]::Delete($pending)
    Get-ChildItem -LiteralPath $Stage -Filter 'paper.dcx.bak-*' -File | Remove-Item
}
foreach ($path in $files.Keys) {
    if ($Stage) {
        if ($originals.ContainsKey($path)) {
            [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName("$Stage/$path")) | Out-Null
            [IO.File]::WriteAllBytes("$Stage/$path", $originals[$path])
        } else {
            Add-Content -LiteralPath "$Stage/new-files.txt" -Value $path -Encoding utf8
        }
    }
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName("$OutputDir/$path")) | Out-Null
    [IO.File]::WriteAllBytes("$OutputDir/$path", $files[$path])
    Write-Output "Verified $path"
}
if ($Mapping) {
    @{display=$ids; skills=$skills} | ConvertTo-Json -Compress | Set-Content -LiteralPath $Mapping -Encoding utf8
}
