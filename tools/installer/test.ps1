#Requires -Version 7.2
# End-to-end, never run Sekiro or install into the input game.
param([string]$Game='D:\game\steam\steamapps\common\Sekiro')
$ErrorActionPreference='Stop'
$root=(Resolve-Path "$PSScriptRoot/../..").Path
$exe="$root/dist/SpiritJutsu-Setup.exe"
$dir=[IO.Directory]::CreateTempSubdirectory('BI 测试 ').FullName
$mod="$dir/custom"
function Check($ok,$description) { if (!$ok) { throw "$description ($dir)" } }
function Run($mode,$lang='zh',$expect=0) {
    $path=if ($mode -eq 'startup') { "$dir/BI-Setup.exe" } else { $exe }
    $p=Start-Process -FilePath $path -ArgumentList "$mode ""$dir"" $lang" -WindowStyle Hidden -PassThru -Wait
    Check ($p.ExitCode -eq $expect) "$mode returned $($p.ExitCode), expected $expect"
}
function Hash($file) { (Get-FileHash -LiteralPath $file).Hash }
Write-Host $dir
New-Item -ItemType File "$dir/sekiro.exe" | Out-Null
Copy-Item "$Game/oo2core_6_win64.dll" $dir
$env:PATH="$dir;$env:PATH"
Add-Type -LiteralPath "$root/tools.must-gitignore/3-DSA 4.9.9/SoulsFormats.dll"
$defs="$root/Smithbox/src/Smithbox.Data/Assets/PARAM/SDT/Defs"
$param='param/gameparam/gameparam.parambnd.dcx'
$msg='msg/engus/item.msgbnd.dcx'
foreach ($file in $param,$msg) { [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName("$mod/$file")) | Out-Null }
function ReadTable($binder,$name) {
    $file=$binder.Files | Where-Object Name -like "*\$name.param"
    $table=[SoulsFormats.PARAM]::Read($file.Bytes)
    $table.ApplyParamdef([SoulsFormats.PARAMDEF]::XmlDeserialize("$defs/$name.xml"))
    return $table
}
$b=[SoulsFormats.BND4]::Read("$Game/$param")
foreach ($name in 'SkillParam','EquipParamWeapon') {
    $table=ReadTable $b $name
    $occupied=if ($name -eq 'SkillParam') { @(680,608,1000) } else { @(675000,660900,680000) }
    foreach ($id in $occupied) {
        $row=[SoulsFormats.PARAM+Row]::new($id,'foreign',$table.AppliedParamdef)
        $table.Rows.Add($row)
    }
    ($b.Files | Where-Object Name -like "*\$name.param").Bytes=$table.Write()
}
$b.Write("$mod/$param",[SoulsFormats.DCX+Type]::DCX_DFLT_11000_44_9)
$b=[SoulsFormats.BND4]::Read("$Game/$msg")
$file=$b.Files | Where-Object ID -eq 21
$t=[SoulsFormats.FMG]::Read($file.Bytes)
$t[661100]='foreign description'
$file.Bytes=$t.Write()
$b.Write("$mod/$msg",[SoulsFormats.DCX+Type]::DCX_DFLT_11000_44_9)
$ph=Hash "$mod/$param"
$mh=Hash "$mod/$msg"
# A native DLL fixture stands in for a different proxy. Never load it.
Copy-Item "$root/target/release/version.dll" "$dir/dinput8.dll"
Copy-Item "$dir/oo2core_6_win64.dll" "$dir/dinput8_other.dll"
$engineHash=Hash "$root/third_party/modengine/dinput8_modengine.dll"
$proxy=Hash "$dir/dinput8.dll"
$occupied=Hash "$dir/dinput8_other.dll"
$ini=@'
[misc]
chainDInput8DLLPath="\another.dll"
skipLogos=0
[files]
 useModOverrideDirectory = 0 ; 保留此注释
modOverrideDirectory="\custom"
[other]
loadUXMFiles=1
'@
$ini | Set-Content "$dir/modengine.ini" -Encoding utf8BOM
$original=[IO.File]::ReadAllText("$dir/modengine.ini")
'# ui language: zh','personal: 42' | Set-Content "$dir/battle_instinct.cfg"
'preserve' | Set-Content "$dir/battle_instinct_keybinds.json"
Run install en
Check ((Hash "$dir/dinput8_other_2.dll") -eq $proxy -and (Hash "$dir/dinput8_other.dll") -eq $occupied) 'proxy name collision'
Check ((Hash "$dir/dinput8_modengine.dll") -eq $engineHash) 'missing engine'
$patched=[IO.File]::ReadAllText("$dir/modengine.ini")
Check (($patched.Replace('useModOverrideDirectory = 1','useModOverrideDirectory = 0') -creplace 'loadUXMFiles=0\r?\n','') -ceq $original) 'unrelated INI edits'
Check (!(Test-Path "$dir/mods")) 'wrong target'
$state=Get-Content "$dir/BI-install.json" -Raw | ConvertFrom-Json
Check ($state.version -eq 2 -and $state.batches.PSObject.Properties.Name.Count -eq 1) 'missing installation batch'
Move-Item "$dir/BI-install.json" "$dir/BI-data/install.json"
Run uninstall zh 1
Check ((Get-Content "$dir/BI-setup.log" -Raw) -match 'mod安装日志不存在，卸载失败') 'wrong missing log error'
Check ((Test-Path "$dir/BI-Setup.exe") -and (Test-Path "$dir/BI-data/install.json")) 'uninstall without journal'
Move-Item "$dir/BI-data/install.json" "$dir/BI-install.json"
$ids=$state.maps.custom
Check ($ids.skills[0] -notin 680,1000 -and $ids.skills[4] -ne 608) 'skill overlap'
Check ($ids.display[0] -notin 675000,680000 -and $ids.display[2] -ne 660900 -and $ids.display[4] -ne 661100) 'display overlap'
$b=[SoulsFormats.BND4]::Read("$mod/$param")
$skills=ReadTable $b 'SkillParam'
foreach ($i in 0..4) { Check ($skills[$ids.skills[$i]]['virtualWeaponId'].Value -eq $ids.display[$i]) 'bad link' }
Check ($skills[680].Name -eq 'foreign') 'lost foreign row'
$b=[SoulsFormats.BND4]::Read("$mod/$msg")
$t=[SoulsFormats.FMG]::Read(($b.Files | Where-Object ID -eq 21).Bytes)
Check ($t[661100] -eq 'foreign description' -and $t[$ids.display[4]] -match 'deflections') 'text conflict'
$events=[SoulsFormats.EMEVD]::Read("$mod/event/common.emevd.dcx")
$event=$events.Events | Where-Object ID -eq 16161981
Check ([BitConverter]::ToInt32($event.Instructions[3].ArgData,0) -eq $ids.skills[0]) 'bad grant'
Check ((Get-Content "$dir/battle_instinct.cfg" -Raw) -match 'en\s+personal: 42') 'lost config'
$time=(Get-Item "$mod/$param").LastWriteTimeUtc
Run startup
Run install en
# A cfg-only change must not suspend native skills on this launch.
Add-Content "$dir/battle_instinct.cfg" 'personal2: 123'
Run startup
Check ((Get-Item "$mod/$param").LastWriteTimeUtc -eq $time) 'non-idempotent write'
Check (!(Test-Path "$dir/dinput8_other_3.dll")) 'duplicate proxy'
$action="$mod/chr/c0000.behbnd.dcx"
$actionHash=Hash $action
Remove-Item -LiteralPath $action
Run startup zh 12
Check ((Hash $action) -eq $actionHash) 'missing animation file was not repaired'
Remove-Item -LiteralPath "$dir/dinput8_other_2.dll"
Run startup zh 11
Check ((Hash "$dir/dinput8_other_2.dll") -eq $proxy) 'missing chain was not repaired'
[IO.File]::WriteAllText("$dir/modengine.ini",$patched.Replace('\custom','\other')+"later=1",[Text.UTF8Encoding]::new($true))
Run startup zh 10
Check (Test-Path "$dir/other/$param") 'did not follow new directory'
# Simulate another mod replacing only one original archive between launches.
Copy-Item -LiteralPath "$Game/$msg" -Destination "$dir/other/$msg" -Force
Run startup zh 10
Run startup
Check ((Hash "$dir/other/$msg") -ne (Hash "$Game/$msg")) 'replacement was not patched'
$menu="$dir/other/menu/02_200_mainmenu.gfx"
$bytes=[IO.File]::ReadAllBytes($menu)
[IO.File]::WriteAllText($menu,'foreign')
Run uninstall zh 1
Check ((Test-Path "$dir/dinput8.dll") -and [IO.File]::ReadAllText($menu) -eq 'foreign') 'partial uninstall'
[IO.File]::WriteAllBytes($menu,$bytes)
Run uninstall
Check (!(Test-Path "$dir/BI-install.json") -and !(Test-Path "$dir/BI-data") -and !(Test-Path "$dir/BI-backups")) 'installer residue'
Check ((Test-Path "$mod") -and !(Test-Path "$mod/chr") -and !(Test-Path "$dir/other/chr")) 'directory cleanup'
Check ((Hash "$mod/$param") -eq $ph -and (Hash "$mod/$msg") -eq $mh) 'restore mismatch'
Check ((Hash "$dir/dinput8.dll") -eq $proxy -and !(Test-Path "$dir/dinput8_other_2.dll")) 'proxy restore'
Check ((Hash "$dir/dinput8_other.dll") -eq $occupied) 'foreign proxy changed'
Check ([IO.File]::ReadAllText("$dir/modengine.ini") -ceq ($original.Replace('\custom','\other')+"later=1")) 'INI rollback lost edits'
Check (!(Test-Path "$dir/dinput8_modengine.dll") -and !(Test-Path "$dir/other/$param")) 'uninstall incomplete'
Check ((Get-Content "$dir/battle_instinct.cfg" -Raw) -match 'zh\s+personal: 42\s+personal2: 123') 'language rollback lost user edits'
Check ((Get-Content "$dir/battle_instinct_keybinds.json") -eq 'preserve') 'lost bindings'
Check ((Hash "$dir/other/$msg") -eq (Hash "$Game/$msg")) 'replacement not restored'
Check ((Get-Content "$dir/BI-setup.log" -Raw) -match '文件已被修改') 'missing conflict diagnostic'
# When the original proxy is itself ModEngine, preserve exactly one copy.
Copy-Item "$root/third_party/modengine/dinput8_modengine.dll" "$dir/dinput8.dll" -Force
Remove-Item -LiteralPath "$dir/dinput8_other.dll"
'[files]','loadUXMFiles=1','useModOverrideDirectory=0','; missing directory' | Set-Content "$dir/modengine.ini" -Encoding unicode
$before=Hash "$dir/modengine.ini"
Run install
Check ((Hash "$dir/dinput8_modengine.dll") -eq $engineHash -and !(Test-Path "$dir/dinput8_other.dll")) 'wrong ModEngine name'
Check (Test-Path "$dir/mods/$param") 'missing default directory'
Check ((Get-Content "$dir/modengine.ini" -Raw) -match 'loadUXMFiles=0') 'UXM not disabled'
Run uninstall
Check (!(Test-Path "$dir/mods")) 'left default mods directory'
Check ((Hash "$dir/dinput8.dll") -eq $engineHash -and (Hash "$dir/modengine.ini") -eq $before) 'byte-exact rollback'
# Older installers stored only the file table and mappings. Only Install may migrate it.
Run install
$old=Get-Content "$dir/BI-install.json" -Raw | ConvertFrom-Json -AsHashtable
$old.version=1
foreach ($key in 'batches','directories','watchFile') { $old.Remove($key) }
$old | ConvertTo-Json -Depth 10 | Set-Content "$dir/BI-data/install.json"
Remove-Item -LiteralPath "$dir/BI-install.json"
Run install
Check ((Test-Path "$dir/BI-install.json") -and !(Test-Path "$dir/BI-data/install.json")) 'migration failed'
Run uninstall
Check ((Hash "$dir/modengine.ini") -eq $before) 'lost original during migration'
'[files]','modOverrideDirectory="\one"','modOverrideDirectory="\two"' | Set-Content "$dir/modengine.ini"
$before=Hash "$dir/modengine.ini"
Run install zh 1
Check ((Hash "$dir/dinput8.dll") -eq $engineHash -and (Hash "$dir/modengine.ini") -eq $before -and !(Test-Path "$dir/BI-Setup.exe")) 'partial conflict write'
Write-Host 'PASS'
if ([IO.Path]::GetDirectoryName($dir) -eq [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetTempPath()) -and
    [IO.Path]::GetFileName($dir).StartsWith('BI 测试 ')) { Remove-Item -LiteralPath $dir -Recurse -Force }
