#Requires -Version 7.2
param([string]$Game='D:\game\steam\steamapps\common\Sekiro',[switch]$ReusePayload)
$ErrorActionPreference='Stop'
$root=(Resolve-Path "$PSScriptRoot/../..").Path
Set-Location $root
$zip="$root/target/installer.zip"
Add-Type -AssemblyName System.IO.Compression.FileSystem
if (!$ReusePayload) {
    cargo build --release --workspace
    if ($LASTEXITCODE) { throw 'Rust build failed' }
    $dotnet="$root/sekmod-tools/dotnet10/dotnet.exe"
    if (!(Test-Path $dotnet)) { $dotnet='dotnet' }
    & $dotnet publish tools/ashina_step/AshinaStep.csproj -c Release -r win-x64 --self-contained true -p:PublishSingleFile=true -p:EnableCompressionInSingleFile=true -o target/step-installer
    if ($LASTEXITCODE) { throw 'AshinaStep build failed' }
    [IO.File]::WriteAllBytes($zip,[byte[]]@())
}
$archive=[IO.Compression.ZipFile]::Open($zip,'Update')
function Add-Payload($src,$name) {
    $archive.GetEntry($name)?.Delete()
    [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive,[IO.Path]::GetFullPath($src),$name,'Fastest') | Out-Null
}
try {
    $archive.GetEntry('auto_alt_tab.ps1')?.Delete()
    if (!$ReusePayload) {
        foreach ($f in Get-ChildItem -LiteralPath $PSHOME -File -Recurse) {
            $rel=[IO.Path]::GetRelativePath($PSHOME,$f.FullName).Replace('\','/')
            if ($rel -notmatch '^(preview/|Modules/(Pester|PSReadLine)/)') { Add-Payload $f.FullName "shell/$rel" }
        }
        Add-Payload 'target/step-installer/AshinaStep.exe' 'AshinaStep.exe'
        Add-Payload 'tools.must-gitignore/3-DSA 4.9.9/SoulsFormats.dll' 'SoulsFormats.dll'
        foreach ($def in 'SkillParam','EquipParamWeapon','ItemLotParam') {
            Add-Payload "Smithbox/src/Smithbox.Data/Assets/PARAM/SDT/Defs/$def.xml" "$def.xml"
        }
    }
    # Only use the verified loose inputs, never a local mod's complete binder.
    $base=@{
        'param/gameparam/gameparam.parambnd.dcx'='A41A78778A361BCF8D52DB9ADB6F55EB205193A32916EB0A44D57C6F01B06CE6'
        'event/common.emevd.dcx'='7A8A238C986F67E3252381BFD56E8B092CDF3B1A56AAF213EB262B182EBF1537'
        'menu/02_200_mainmenu.gfx'='F758E2E1402D1BE535E48BC7EC4A6F5BE24900DFF7C3BCE1FAA350ABBF006950'
        'menu/02_202_equipweaponselect.gfx'='23600FA6118AC64169EB2839BCC44B6DAD87810E13F080CEABA0311539CC7FE1'
        'msg/zhocn/item.msgbnd.dcx'='B78DAEA27FFC16E071728EFC763A3816F195ED42147A61B28A9FB898544A146F'
        'msg/engus/item.msgbnd.dcx'='7CCC57F94C98C0F62C7CCB58BF7855E5EA9F237A52B48051E0E00A7225029664'
    }
    Add-Type -LiteralPath "$root/tools.must-gitignore/3-DSA 4.9.9/SoulsFormats.dll"
    $env:PATH="$Game;$env:PATH"
    foreach ($file in $base.Keys) {
        $source="$Game/$file"
        if ((Get-FileHash -LiteralPath $source).Hash -ne $base[$file]) { throw "Unexpected base: $file" }
        if ($file.EndsWith('.dcx')) {
            $raw=[SoulsFormats.DCX]::Decompress($source)
            $source="$root/target/installer-base.dcx"
            [SoulsFormats.DCX]::Compress($raw,[SoulsFormats.DCX+Type]::DCX_DFLT_11000_44_9,$source)
        }
        Add-Payload $source "base/$file"
    }
    Add-Payload 'target/release/sekiro_battle_instinct.dll' 'dinput8.dll'
    Add-Payload 'target/release/version.dll' 'version.dll'
    Add-Payload 'target/release/bi-stage.exe' 'bi-stage.exe'
    Add-Payload 'res/battle_instinct_zh.cfg' 'zh.cfg'
    Add-Payload 'res/battle_instinct.cfg' 'en.cfg'
    Add-Payload 'tools/installer/loader.ps1' 'loader.ps1'
    foreach ($file in 'tools/patch_paper_params.ps1','tools/ashina_step/build_native_skills.ps1','third_party/modengine/dinput8_modengine.dll','third_party/modengine/modengine.ini','tools/installer/setup.ps1','THIRD_PARTY_NOTICES.md') {
        Add-Payload $file (Split-Path $file -Leaf)
    }
} finally { $archive.Dispose() }
& "$env:WINDIR/Microsoft.NET/Framework64/v4.0.30319/csc.exe" /nologo /target:winexe /platform:x64 /codepage:65001 /out:dist\SpiritJutsu-Setup.exe /resource:target\installer.zip,payload /r:System.IO.Compression.dll /r:System.IO.Compression.FileSystem.dll tools\installer\Launcher.cs
if ($LASTEXITCODE) { throw 'Launcher build failed' }
