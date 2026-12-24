#Requires -Version 7.2
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$PSStyle.OutputRendering='PlainText'
$game=$env:BI_GAME
$mode=$env:BI_MODE
$lang=$env:BI_LANG
$setup=$env:BI_SELF
$work=$PSScriptRoot
$stateName='BI-install.json'
$legacyState='BI-data/install.json'
$watchName='BI-data/watch.txt'
$cfg='battle_instinct.cfg'
$languageLine='(?im)^([ \t#]*(?:ui language|界面语言)[ \t]*:[ \t]*)[^\r\n]*'
$param='param/gameparam/gameparam.parambnd.dcx'
$menus=@('menu/02_200_mainmenu.gfx','menu/02_202_equipweaponselect.gfx')
$native=@($param,'event/common.emevd.dcx')
foreach ($locale in 'zhocn','engus','zhotw','thath','jpnjp') { $native+="msg/$locale/item.msgbnd.dcx" }
$actions=@('chr/c0000_a000_hi.anibnd.dcx','chr/c0000.anibnd.dcx','chr/c0000.behbnd.dcx','action/script/c0000_transition.hks')
$rootFiles=@('BI-Setup.exe','version.dll','dinput8.dll','dinput8_modengine.dll','modengine.ini',$cfg,'BI-data/ids.txt')
$changes=[ordered]@{}
$observed=@{}
$watch=@{}
$batch='BI-backups/'+[Guid]::NewGuid().ToString('N')
function LocalPath([string]$name) {
    $path=$game
    foreach ($part in $name.Split([char[]]'/\')) {
        if (!$part -or $part -match '[:*?"<>|]|[. ]$') { throw "Unsafe path: $name" }
        $path=[IO.Path]::Combine($path,$part)
        if ((Test-Path -LiteralPath $path) -and ([IO.File]::GetAttributes($path) -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Redirected path: $path"
        }
    }
    return $path
}
function Digest($file) {
    if ([IO.Directory]::Exists($file)) { throw "Expected a file: $file" }
    if (![IO.File]::Exists($file)) { return '-' }
    return (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
}
function Observe($name) {
    if (!$observed.ContainsKey($name)) { $observed[$name]=Digest (LocalPath $name) }
    return $observed[$name]
}
function CopyFile($from,$to) {
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($to)) | Out-Null
    [IO.File]::Copy($from,$to,$true)
}
function BackupSource($record) {
    if (!$record.before) { return $null }
    if ($record.before -notmatch '^BI-backups/[a-f0-9]{32}/') { throw 'Invalid backup location' }
    $file=LocalPath $record.before
    if ((Digest $file) -ne $record.original) { throw "备份缺失或已改变 / Invalid backup: $file" }
    return $file
}
function Queue($name,$source) {
    $old=Observe $name
    $new=if ($source) { Digest $source } else { '-' }
    if ($source -and $new -eq '-') { throw "Missing payload: $source" }
    if ($old -eq $new) { return }
    $changes[$name]=@{source=$source; hash=$new}
}
function InstallFile($name,$source) {
    Queue $name $source
    if (!$changes.Contains($name)) { return }
    $prior=$state.files[$name]
    $old=Observe $name
    if (!$prior -or $old -ne $prior.hash) {
        $prior=@{original=$old; before=$(if ($old -ne '-') { "$batch/$name" })}
    }
    $prior.hash=$changes[$name].hash
    $state.files[$name]=$prior
}
function CheckGame {
    if ($mode -ne 'startup' -and (Get-Process -Name sekiro -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq "$game\sekiro.exe" })) {
        throw '请先退出只狼 / Close Sekiro first'
    }
}
function Parents([string]$name) {
    while ($name.LastIndexOf('/') -gt 0) {
        $name=$name.Substring(0,$name.LastIndexOf('/'))
        $name
    }
}
function Prune($dirs) {
    foreach ($dir in ($dirs | Sort-Object -Unique | Sort-Object Length -Descending)) {
        $path=LocalPath $dir
        if ([IO.Directory]::Exists($path) -and ![IO.Directory]::GetFileSystemEntries($path).Length) {
            [IO.Directory]::Delete($path,$false)
        }
    }
}
function RecordChanges {
    $entries=[ordered]@{}
    foreach ($name in $changes.Keys) {
        $entries[$name]=@{original=$observed[$name]; hash=$changes[$name].hash}
        foreach ($dir in (Parents $name)) {
            if (![IO.Directory]::Exists((LocalPath $dir))) { $state.directories[$dir]=$true }
        }
    }
    if ($entries.Count) { $state.batches[$batch]=$entries }
}
function Publish {
    if (!$changes.Count) { return }
    $done=[Collections.Generic.List[string]]::new()
    $temporary=@()
    $pending=LocalPath "$batch/.pending"
    foreach ($name in $changes.Keys) {
        $source=$changes[$name].source
        if ($source) {
            $temporary+=@(Parents "$batch/.pending/$name")
            CopyFile $source "$pending/$name"
            if ((Digest "$pending/$name") -ne $changes[$name].hash) { throw "Staging mismatch: $name" }
        }
        if ($observed[$name] -ne '-') {
            # Keep resource inputs. Metadata and uninstall backups are transactional.
            $backup=if ($mode -ne 'uninstall' -and $state.batches[$batch] -and $state.batches[$batch][$name]) {
                LocalPath "$batch/$name"
            } else { "$work/rollback/$name" }
            $changes[$name].rollback=$backup
            CopyFile (LocalPath $name) $backup
            if ((Digest $backup) -ne $observed[$name]) { throw "Backup mismatch: $name" }
        }
    }
    CheckGame
    foreach ($name in $observed.Keys) {
        if ((Digest (LocalPath $name)) -ne $observed[$name]) { throw "File changed during merge: $name" }
    }
    try {
        foreach ($name in $changes.Keys) {
            $dest=LocalPath $name
            if ($changes[$name].source) {
                [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest)) | Out-Null
                [IO.File]::Move("$pending/$name",$dest,($observed[$name] -ne '-'))
            } else { [IO.File]::Delete($dest) }
            $done.Add($name)
        }
    } catch {
        $done.Reverse()
        foreach ($name in $done) {
            $dest=LocalPath $name
            if ($observed[$name] -eq '-') { [IO.File]::Delete($dest) }
            else { CopyFile $changes[$name].rollback $dest }
        }
        throw
    }
    Prune ($temporary | Where-Object { $_ -ne 'BI-backups' })
    if ($mode -eq 'uninstall') { Prune $state.directories.Keys }
}
. "$work/loader.ps1"

# Exact hashes of the preceding local BI release.
$legacy=@{
    'dinput8.dll'='591212295589D1EBEFB2B13F2B6A6D97F1D0DD36FC501CBC1328F50E71355B90'
    'version.dll'='695D8F94FF4458A15202CC7FDFB474DCF1840CAF3099CC877FF9604E4EA04529'
}
function Merge {
    $settings=Prepare-Ini
    $mods=$settings.mods
    $script:activeMods=$mods
    Prepare-Loader $settings.chain
    $stage="$work/stage"
    $tree="$work/tree"
    $map="$work/map.json"
    [IO.Directory]::CreateDirectory($stage) | Out-Null
    if ($state.maps[$mods]) { $state.maps[$mods] | ConvertTo-Json | Set-Content -LiteralPath $map }
    # Retire only an unchanged helper created by this installer. Publish backs it up.
    $helper='auto_alt_tab.ps1'
    $record=$state.files[$helper]
    if ($record -and $record.original -eq '-' -and (Observe $helper) -eq $record.hash) {
        Queue $helper $null
        $state.files.Remove($helper)
    }
    foreach ($name in $rootFiles) {
        $watch[$name]=$true
        if ($name -in $cfg,'BI-data/ids.txt',$iniName,$proxyName,$engineName) { continue }
        $source=if ($name -eq 'BI-Setup.exe') { $setup } else { "$work/$name" }
        $hash=Observe $name
        if ($hash -ne '-') {
            if ($hash -eq (Digest $source)) { continue }
            if ($hash -ne $legacy[$name] -and $hash -ne $state.files[$name].hash) {
                throw "已有其他组件，无法安全替换 / File conflict: $name"
            }
        }
        InstallFile $name $source
    }
    $conf="$work/settings.cfg"
    if ((Observe $cfg) -eq '-') { CopyFile "$work/$lang.cfg" $conf }
    elseif ($state.lang -and $mode -ne 'startup' -and (Observe $cfg) -eq (Digest "$work/$($state.lang).cfg")) {
        CopyFile "$work/$lang.cfg" $conf
    }
    elseif ($mode -eq 'startup') { CopyFile "$game/$cfg" $conf }
    else {
        $text=[IO.File]::ReadAllText("$game/$cfg",[Text.UTF8Encoding]::new($false,$true))
        $matchesBefore=[regex]::Matches($text,$languageLine)
        if ($matchesBefore.Count -gt 1) { throw '配置文件中存在多个界面语言设置' }
        if ($matchesBefore.Count) { $text=$text -replace $languageLine,('$1'+$lang) }
        else { $text="# ui language: "+$lang+[Environment]::NewLine+$text }
        $current=[regex]::Match($text,$languageLine).Value
        if ($matchesBefore[0].Value -cne $current) {
            $previous=$matchesBefore[0].Value
            if ($state.languageEdit -and $previous -ceq $state.languageEdit.current) {
                $previous=$state.languageEdit.previous
            }
            $state.languageEdit=@{previous=$previous; current=$current}
        }
        [IO.File]::WriteAllText($conf,$text)
    }
    InstallFile $cfg $conf
    # Rebuild unmodified outputs from their recorded input. If another mod
    # replaced a file, take that new input instead, independently per file.
    $resources=@()
    foreach ($rel in ($actions+$native+$menus)) {
        $name="$mods/$rel"
        $watch[$name]=$true
        $hash=Observe $name
        $prior=$state.files[$name]
        $source=if ($prior -and $hash -eq $prior.hash) { BackupSource $prior }
            elseif ($hash -ne '-') { LocalPath $name }
        # AshinaStep reads actions directly from the active mod folder.
        if ($rel -in $actions) { $resources+=$rel; continue }
        if (!$source) {
            $watch[$rel]=$true
            if ((Observe $rel) -ne '-') { $source=LocalPath $rel }
            elseif (Test-Path -LiteralPath "$work/base/$rel") { $source="$work/base/$rel" }
            else { continue }
        }
        if ($source) { CopyFile $source "$tree/$rel" }
        $resources+=$rel
    }
    $eventPath=LocalPath "$mods/event"
    $eventCount=1
    foreach ($file in Get-ChildItem -LiteralPath $eventPath -Filter '*.emevd.dcx' -File -ErrorAction SilentlyContinue) {
        if ($file.Name -eq 'common.emevd.dcx') { continue }
        $eventCount++
        $name="$mods/event/"+$file.Name
        $watch[$name]=$true
        Observe $name | Out-Null
    }
    & "$work/AshinaStep.exe" --prepare $game $stage (LocalPath $mods)
    if ($LASTEXITCODE) { throw '动作资源冲突 / AshinaStep merge failed' }
    if ([IO.File]::ReadAllText("$stage/target.txt") -ne (LocalPath $mods)) { throw 'Mod directory changed' }
    foreach ($rel in $actions) {
        if (Test-Path -LiteralPath "$stage/pending/$rel") { CopyFile "$stage/pending/$rel" "$tree/$rel" }
        else { CopyFile (LocalPath "$mods/$rel") "$tree/$rel" }
    }
    & "$work/bi-stage.exe" $tree
    if ($LASTEXITCODE) { throw '菜单或垫步脚本冲突 / Menu or HKS conflict' }
    & "$work/build_native_skills.ps1" -Mods $tree -Game $game -OutputDir "$work/native" -LibraryDir $work -Defs $work -Mapping $map -EventDir $eventPath
    foreach ($rel in $native) {
        if (Test-Path -LiteralPath "$work/native/$rel") { CopyFile "$work/native/$rel" "$tree/$rel" }
    }
    $env:PAPERDOLL_GAME_DIR=$game
    & "$work/patch_paper_params.ps1" -Auto -Apply -Lang $lang -ParamFile "$tree/$param" -CfgFile $conf
    foreach ($rel in $resources) { InstallFile "$mods/$rel" "$tree/$rel" }
    $state.maps[$mods]=Get-Content -LiteralPath $map -Raw | ConvertFrom-Json -AsHashtable
    [IO.File]::WriteAllText("$work/ids.txt",($state.maps[$mods].display -join ' '))
    InstallFile 'BI-data/ids.txt' "$work/ids.txt"
    $state.lang=$lang
    if ($migrate) { Queue $legacyState $null }
    $state.watchFile=$watchName
    RecordChanges
    $state | ConvertTo-Json -Depth 10 -Compress | Set-Content -LiteralPath "$work/state.json"
    Queue $stateName "$work/state.json"
    $watch[$stateName]=$true
    $lines=foreach ($name in ($watch.Keys | Sort-Object)) {
        $hash=if ($changes.Contains($name)) { $changes[$name].hash } else { Observe $name }
        "$hash|$name"
    }
    ($lines+"events=$eventCount|$mods/event") | Set-Content -LiteralPath "$work/watch.txt"
    Queue $watchName "$work/watch.txt"
}

function Undo-Language {
    $edit=$state.languageEdit
    if (!$edit) { return }
    $text=[IO.File]::ReadAllText((LocalPath $cfg),[Text.UTF8Encoding]::new($false,$true))
    $lines=[regex]::Matches($text,$languageLine)
    if ($lines.Count -ne 1 -or $lines[0].Value -cne $edit.current) { return }
    $line=$lines[0]
    $length=$line.Length
    if (!$edit.previous) {
        if ($line.Index -ne 0) { return }
        $length+=[regex]::Match($text.Substring($length),'^\r?\n').Length
    }
    $text=$text.Remove($line.Index,$length).Insert($line.Index,[string]$edit.previous)
    [IO.File]::WriteAllText("$work/undo.cfg",$text)
    Queue $cfg "$work/undo.cfg"
}
function Uninstall {
    foreach ($id in $state.batches.Keys) {
        foreach ($name in $state.batches[$id].Keys) {
            $original=$state.batches[$id][$name].original
            if ($original -eq '-') { continue }
            $path="$id/$name"
            if ((Observe $path) -eq $original) { Queue $path $null }
            foreach ($dir in (Parents $path)) {
                if ($dir -ne 'BI-backups') { $state.directories[$dir]=$true }
            }
        }
    }
    foreach ($name in $state.files.Keys) {
        $record=$state.files[$name]
        $old=Observe $name
        if ($old -eq '-') {
            if ($record.before) { Queue $name (BackupSource $record) }
            continue
        }
        if ($name -eq $iniName -and ($old -ne $record.hash -or $state.ini.partial)) {
            Undo-Ini
            continue
        }
        if ($old -ne $record.hash) {
            if ($name -eq $cfg) { Undo-Language; continue }
            if ($name -eq 'auto_alt_tab.ps1') { continue }
            throw "文件已被修改，已停止卸载 / Changed after install: $name"
        }
        Queue $name (BackupSource $record)
    }
    Queue $watchName $null
    Queue $stateName $null
}

try {
    if ($mode -notin 'install','startup','uninstall' -or $lang -notin 'zh','en' -or ![IO.File]::Exists("$game/sekiro.exe")) {
        throw 'Invalid installer arguments'
    }
    $installed=(Observe $stateName) -ne '-'
    if (!$installed -and $mode -eq 'uninstall') { throw 'mod安装日志不存在，卸载失败' }
    CheckGame
    $migrate=!$installed -and $mode -eq 'install' -and (Observe $legacyState) -ne '-'
    if (!$installed -and !$migrate -and ((Observe 'BI-data/ids.txt') -ne '-' -or (Observe $watchName) -ne '-')) {
        throw '安装记录不完整 / Incomplete installation record'
    }
    $state=if ($installed -or $migrate) {
        $inputName=if ($migrate) { $legacyState } else { $stateName }
        Get-Content -LiteralPath "$game/$inputName" -Raw | ConvertFrom-Json -AsHashtable
    } else { [ordered]@{version=1; files=[ordered]@{}; maps=[ordered]@{}} }
    if (!$installed) {
        if ($state.version -ne 1) { throw 'Unsupported installer state' }
        $state.version=2
        $state.batches=[ordered]@{}
        $state.directories=[ordered]@{}
        if (![IO.Directory]::Exists((LocalPath 'BI-backups'))) { $state.directories['BI-backups']=$true }
    }
    if ($state.version -ne 2 -or ($installed -and ($state.watchFile -ne $watchName -or $state.lang -notin 'zh','en' -or !$state.files.Count -or !$state.maps.Count -or !$state.batches.Count)) -or
        $state.files -isnot [Collections.IDictionary] -or $state.maps -isnot [Collections.IDictionary] -or
        $state.batches -isnot [Collections.IDictionary] -or $state.directories -isnot [Collections.IDictionary]) { throw '安装日志损坏' }
    $allowed=$rootFiles + @('auto_alt_tab.ps1') # legacy journals
    foreach ($dir in $state.maps.Keys) {
        LocalPath $dir | Out-Null
        foreach ($rel in ($actions+$native+$menus)) { $allowed+="$dir/$rel" }
    }
    $parents=@('BI-backups') + @(foreach ($name in $allowed) { Parents $name })
    foreach ($dir in $state.directories.Keys) {
        if ($dir -notin $parents) { throw "Invalid directory: $dir" }
        LocalPath $dir | Out-Null
    }
    $latest=@{}
    foreach ($id in $state.batches.Keys) {
        if ($id -notmatch '^BI-backups/[a-f0-9]{32}$') { throw 'Invalid backup batch' }
        foreach ($name in $state.batches[$id].Keys) {
            $entry=$state.batches[$id][$name]
            if ($entry.original -notmatch '^(-|[a-f0-9]{64})$' -or $entry.hash -notmatch '^(-|[a-f0-9]{64})$') { throw '安装日志损坏' }
            $latest[$name]=$entry.hash
            if ($name -ne $legacyState -and $name -notin $allowed -and $name -notmatch '^dinput8_other(?:_\d+)?\.dll$') { throw "Invalid journal path: $name" }
        }
    }
    foreach ($name in $latest.Keys) {
        if ($latest[$name] -ne '-' -and $state.files[$name].hash -ne $latest[$name]) { throw "安装日志不完整: $name" }
    }
    foreach ($name in $state.files.Keys) {
        $record=$state.files[$name]
        if ($record.hash -notmatch '^[a-f0-9]{64}$' -or
            ($record.original -eq '-' -and $record.before) -or
            ($record.original -ne '-' -and ($record.original -notmatch '^[a-f0-9]{64}$' -or $record.before -notmatch ('^BI-backups/[a-f0-9]{32}/'+[regex]::Escape($name)+'$')))) { throw "Invalid record: $name" }
        if ($installed -and $record.before) {
            $id=$record.before.Split('/')[0..1] -join '/'
            if (!$state.batches[$id] -or $state.batches[$id][$name].original -ne $record.original) { throw "安装日志缺少备份记录: $name" }
        }
        if ($migrate -and $record.before) {
            $id=($record.before.Split('/')[0..1] -join '/')
            if (!$state.batches[$id]) { $state.batches[$id]=[ordered]@{} }
            $state.batches[$id][$name]=@{original=$record.original; hash=$record.hash}
        }
        if ($name -notin $allowed -and $name -notmatch '^dinput8_other(?:_\d+)?\.dll$') { throw "Unknown managed path: $name" }
    }
    if ($mode -eq 'startup') {
        if (!$installed) { throw 'Missing installation record' }
        $lang=$state.lang
    }
    if ($mode -eq 'uninstall') { Uninstall } else { Merge }
    Publish
    if ($mode -eq 'startup' -and $changes.Count) {
        if ($changes.Contains($iniName) -or ($changes.Keys -like 'dinput8*.dll')) { exit 11 }
        # Updating only the state/watch files (e.g. a keybind setting) needs no restart.
        if ($changes.Contains('BI-data/ids.txt')) { exit 10 }
        foreach ($rel in ($menus+$native)) {
            if ($changes.Contains("$activeMods/$rel")) { exit 10 }
        }
        foreach ($rel in $actions) {
            if ($changes.Contains("$activeMods/$rel")) { exit 12 }
        }
    }
} catch {
    [Console]::Error.WriteLine($_.Exception.Message + [Environment]::NewLine + $_.ScriptStackTrace)
    exit 1
}
