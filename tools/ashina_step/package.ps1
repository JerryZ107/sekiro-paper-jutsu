# Build the append-only sidestep installer. Never put loose player replacements
# in the top-level mods directory of either release archive.
param([switch]$Pack)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$publish = Join-Path $root 'target/step-installer'
$dotnet = Join-Path $root 'sekmod-tools/dotnet10/dotnet.exe'
if (!(Test-Path -LiteralPath $dotnet)) { $dotnet = 'dotnet' }
& $dotnet publish "$PSScriptRoot/AshinaStep.csproj" -c Release -r win-x64 --self-contained true -p:PublishSingleFile=true -p:EnableCompressionInSingleFile=true -o $publish
if ($LASTEXITCODE) {throw 'Failed to build AshinaStep'}
$exe = Join-Path $publish 'AshinaStep.exe'
foreach ($lang in 'zh','en') {
    $dist = Join-Path $root "dist/$lang"
    Copy-Item -LiteralPath $exe -Destination $dist -Force
    if (!$Pack) {continue}
    $stage = Join-Path $root ("target/step-package-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $stage | Out-Null
    Copy-Item -LiteralPath $exe -Destination $stage
    Copy-Item -LiteralPath "$PSScriptRoot/install-$lang.txt" -Destination "$stage/README.txt"
    foreach ($name in 'dinput8.dll','battle_instinct.cfg','dinput8_modengine.dll','modengine.ini','version.dll','auto_alt_tab.ps1') {
        Copy-Item -LiteralPath "$dist/$name" -Destination $stage
    }
    New-Item -ItemType Directory -Path "$stage/mods/param/gameparam" | Out-Null
    Copy-Item -LiteralPath "$root/third_party/gameparam/gameparam.parambnd.dcx" -Destination "$stage/mods/param/gameparam"
    Compress-Archive -Path "$stage/*" -DestinationPath "$root/battle-instinct_$lang.zip" -Force
    Compress-Archive -LiteralPath "$stage/AshinaStep.exe","$stage/README.txt" -DestinationPath "$root/battle-instinct_ashina-step_$lang.zip" -Force
}
