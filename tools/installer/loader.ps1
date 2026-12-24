# Loader changes are queued with the resource edits, including reverse edits.
$iniName='modengine.ini'
$proxyName='dinput8.dll'
$engineName='dinput8_modengine.dll'
$required=[ordered]@{loadUXMFiles='0'; useModOverrideDirectory='1'; modOverrideDirectory='"\mods"'}

function Read-Ini {
    $path=LocalPath $iniName
    $bytes=[IO.File]::ReadAllBytes($path)
    $stream=[IO.StreamReader]::new($path,[Text.UTF8Encoding]::new($false,$true),$true)
    try {
        try {
            $text=$stream.ReadToEnd()
            $encoding=$stream.CurrentEncoding
        } catch [Text.DecoderFallbackException] {
            $encoding=[Text.Encoding]::GetEncoding([Globalization.CultureInfo]::CurrentCulture.TextInfo.ANSICodePage)
            $text=$encoding.GetString($bytes)
        }
    } finally { $stream.Dispose() }
    if (![Linq.Enumerable]::SequenceEqual($bytes,[byte[]]($encoding.GetPreamble()+$encoding.GetBytes($text))) -or $text.Contains([char]0)) {
        throw '无法无损读取 modengine.ini / Unsupported encoding'
    }
    $nl=if ($text.Contains("`r`n") -or !$text.Contains("`n")) { "`r`n" } else { "`n" }
    $lines=[Collections.Generic.List[string]]::new()
    foreach ($line in [regex]::Matches($text,'[^\n]*\n|[^\n]+$')) { $lines.Add($line.Value) }
    return @{encoding=$encoding; lines=$lines; nl=$nl}
}
function Write-Ini($ini) {
    $file="$work/merged.ini"
    [IO.File]::WriteAllText($file,($ini.lines -join ''),$ini.encoding)
    return $file
}
function IniLayout($ini) {
    $section=''
    $layout=@{header=-1; first=-1; keys=@{}; chain=''}
    for ($i=0; $i -lt $ini.lines.Count; $i++) {
        $line=$ini.lines[$i]
        if ($line -match '^\s*\[([^\]]+)\]') {
            $section=$Matches[1].Trim()
            if ($section -eq 'files') {
                if ($layout.header -ge 0) { throw 'modengine.ini: duplicate [files]' }
                $layout.header=$i
            }
            continue
        }
        if ($line -notmatch '^([ \t]*([\w]+)[ \t]*=[ \t]*)("[^"\r\n]*"|[^";#\r\n]*?)([ \t]*(?:[;#][^\r\n]*)?\r?\n?)\z') {
            if ($section -in '','files','misc' -and $line -match '^\s*(useModOverrideDirectory|modOverrideDirectory|loadUXMFiles|chainDInput8DLLPath)\b') {
                throw "modengine.ini: invalid setting $line"
            }
            continue
        }
        $key=$Matches[2]
        if ($key -eq 'chainDInput8DLLPath' -and $section -in '','misc') {
            if ($layout.chain) { throw 'modengine.ini: duplicate chainDInput8DLLPath' }
            $layout.chain=$Matches[3].Trim('"').Replace('\','/').TrimStart('/') -replace '^(\./)+',''
        }
        if ($section -notin '','files' -or !$required.Contains($key)) { continue }
        if ($layout.keys.ContainsKey($key)) { throw "modengine.ini: duplicate $key" }
        if (!$section -and $layout.first -lt 0) { $layout.first=$i }
        $layout.keys[$key]=@{index=$i; prefix=$Matches[1]; value=$Matches[3]; suffix=$Matches[4]}
    }
    if ($layout.first -ge 0 -and $layout.header -ge 0) { throw 'modengine.ini: ambiguous [files] settings' }
    return $layout
}

function Prepare-Ini {
    $watch[$iniName]=$true
    $hash=Observe $iniName
    if ($hash -eq '-') {
        InstallFile $iniName "$work/$iniName"
        $state.ini=$null
        return @{mods='mods'; chain=''}
    }
    $ini=Read-Ini
    $layout=IniLayout $ini
    $dir=$layout.keys.modOverrideDirectory.value
    if (!$dir -or $dir -eq '""') { $dir=$required.modOverrideDirectory }
    $dir=$dir.Trim('"').Replace('\','/').TrimEnd('/') -replace '^/','' -replace '^(\./)+',''
    if ($dir -match '^(BI-data|BI-backups)(/|$)') { throw "Reserved folder: $dir" }
    LocalPath $dir | Out-Null
    if (!$state.ini) { $state.ini=@{keys=@{}; header=$false; partial=$false} }
    $journal=$state.ini
    if ($state.files[$iniName] -and $hash -ne $state.files[$iniName].hash) { $journal.partial=$true }
    $missing=@()
    foreach ($key in $required.Keys) {
        $item=$layout.keys[$key]
        $want=$required[$key]
        if (!$item) {
            $missing+="$key=$want"
            $journal.keys[$key]=@{added=$true; value=$want}
            continue
        }
        $prior=$journal.keys[$key]
        if ($prior -and $item.value -cne $prior.value) { $journal.keys.Remove($key) }
        $value=$item.value.Trim('"')
        if ($key -eq 'modOverrideDirectory' -and $value) { continue }
        if ($value -eq $want) { continue }
        if ($key -ne 'modOverrideDirectory' -and $value -notin '','0','1') { throw "modengine.ini: invalid $key" }
        if ($item.value.StartsWith('"') -and $key -ne 'modOverrideDirectory') { $want='"'+$want+'"' }
        $journal.keys[$key]=@{added=$false; old=$item.value; value=$want}
        $ini.lines[$item.index]=$item.prefix+$want+$item.suffix
    }
    $at=$layout.header
    if ($at -lt 0) {
        $at=if ($layout.first -ge 0) { $layout.first } else { 0 }
        $ini.lines.Insert($at,'[files]'+$ini.nl)
        $journal.header=$true
    }
    if ($missing.Count -and !$ini.lines[$at].EndsWith("`n")) { $ini.lines[$at]+=$ini.nl }
    foreach ($line in $missing) { $ini.lines.Insert((++$at),$line+$ini.nl) }
    InstallFile $iniName (Write-Ini $ini)
    return @{mods=$dir; chain=$layout.chain}
}

# If another mod changed the INI, reverse only values we can still identify.
function Undo-Ini {
    if (!$state.ini) { return }
    $ini=Read-Ini
    $layout=IniLayout $ini
    foreach ($key in $required.Keys) {
        $prior=$state.ini.keys[$key]
        $item=$layout.keys[$key]
        if (!$prior -or !$item -or $item.value -cne $prior.value) { continue }
        if (!$prior.added) {
            $ini.lines[$item.index]=$item.prefix+$prior.old+$item.suffix
        } elseif ($item.prefix -ceq "$key=" -and !$item.suffix.Trim()) {
            $ini.lines[$item.index]=''
        }
    }
    $at=$layout.header
    if ($state.ini.header -and $at -ge 0 -and $ini.lines[$at].Trim() -ceq '[files]') {
        $empty=$true
        for ($i=$at+1; $i -lt $ini.lines.Count -and $ini.lines[$i] -notmatch '^\s*\['; $i++) {
            if ($ini.lines[$i] -match '^\s*[^;#\s]') { $empty=$false; break }
        }
        if ($empty) { $ini.lines[$at]='' }
    }
    Queue $iniName (Write-Ini $ini)
}

# Inspect the PE without loading any code into the installer.
function Is-Engine($path) {
    $reader=[Reflection.PortableExecutable.PEReader]::new([IO.File]::OpenRead($path))
    try {
        $headers=$reader.PEHeaders
        if (!$headers.IsDll -or $headers.CoffHeader.Machine -ne 'Amd64' -or $headers.CorHeader) {
            throw "需要原生 64 位 DLL / Unsupported proxy: $path"
        }
    } finally { $reader.Dispose() }
    $bytes=[IO.File]::ReadAllBytes($path)
    foreach ($encoding in [Text.Encoding]::Unicode,[Text.Encoding]::ASCII) {
        $text=$encoding.GetString($bytes)
        if ($text -match 'battle_instinct\.cfg' -and $text -match 'dinput8_modengine\.dll') {
            throw "无法识别的魄术版本 / Unrecognized SPIRIT JUTSU proxy: $path"
        }
        if ($text -match 'modengine\.ini' -and $text -match 'useModOverrideDirectory' -and $text -match 'chainDInput8DLLPath') { return $true }
    }
    return $false
}

function Prepare-Loader($chain) {
    $proxy=Observe $proxyName
    $engine=Observe $engineName
    $watch[$proxyName]=$watch[$engineName]=$true
    if ($chain -in $proxyName,$engineName) { throw "modengine.ini: recursive chainDInput8DLLPath=$chain" }
    $chainHash=if ($chain) {
        $watch[$chain]=$true
        Observe $chain
    }
    $foreign=$proxy -notin '-',(Digest "$work/$proxyName"),$legacy[$proxyName],$state.files[$proxyName].hash
    $source=LocalPath $proxyName
    $isEngine=$foreign -and (Is-Engine $source)
    if ($engine -ne '-') {
        if ($engine -ne (Digest "$work/$engineName") -and !(Is-Engine (LocalPath $engineName))) {
            throw "ModEngine 文件名被其他组件占用 / File conflict: $engineName"
        }
        if ($isEngine -and $proxy -ne $engine -and $engine -ne $state.files[$engineName].hash) {
            throw '检测到两份不同的 ModEngine / Conflicting ModEngine versions'
        }
    }
    if ($isEngine) {
        InstallFile $engineName $source
    } elseif ($engine -eq '-') {
        InstallFile $engineName "$work/$engineName"
    }

    # Reuse a matching copy that ModEngine or the BI chain already loads.
    if ($foreign -and !$isEngine -and $chainHash -ne $proxy) {
        $match=$null
        foreach ($f in Get-ChildItem -LiteralPath $game -Filter 'dinput8_*.dll' -File) {
            if ((Observe $f.Name) -eq $proxy) { $match=$f.Name; break }
        }
        if (!$match) {
            $match='dinput8_other.dll'
            for ($i=2; (Observe $match) -ne '-' -or $chain -eq $match; $i++) {
                $match="dinput8_other_$i.dll"
            }
            InstallFile $match $source
        }
        $watch[$match]=$true
    }
    # A later manual proxy update supersedes the previous renamed copy.
    foreach ($name in @($state.files.Keys)) {
        if ($name -notmatch '^dinput8_other(?:_\d+)?\.dll$') { continue }
        $record=$state.files[$name]
        $actual=Observe $name
        if ($actual -ne '-' -and $actual -ne $record.hash) { throw "链载文件已改变 / Changed proxy: $name" }
        if ($foreign -and ($isEngine -or $record.hash -ne $proxy -or $chainHash -eq $proxy) -and $chain -ne $name) {
            Queue $name $null
            $state.files.Remove($name)
            continue
        }
        $watch[$name]=$true
        if ($actual -eq '-' -and !$changes.Contains($name)) {
            $backup=BackupSource $state.files[$proxyName]
            if (!$backup -or (Digest $backup) -ne $record.hash) { throw "Missing proxy backup: $name" }
            Queue $name $backup
        }
    }
    InstallFile $proxyName "$work/$proxyName"
}
