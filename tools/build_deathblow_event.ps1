#Requires -Version 7.2
# Build a separate common.emevd.dcx for Resurrection. Disable the DLL's
# deathblow paper feature when installing this file to avoid double awards.
param(
    [Parameter(Mandatory)][string]$Mods,
    [Parameter(Mandatory)][string]$OutputFile,
    [string]$LibraryDir = "$PSScriptRoot/../tools.must-gitignore/3-DSA 4.9.9"
)
$ErrorActionPreference = 'Stop'
if (Test-Path -LiteralPath $OutputFile) { throw 'Choose a new output file' }
$LibraryDir = (Resolve-Path -LiteralPath $LibraryDir).Path
$env:PATH = "$LibraryDir;$env:PATH"
[Text.Encoding]::RegisterProvider([Text.CodePagesEncodingProvider]::Instance)
Add-Type -LiteralPath "$LibraryDir/SoulsFormats.dll"

# Confirm the actual deployed lot and its guaranteed single normal emblem.
$b = [SoulsFormats.BND4]::Read("$Mods/param/gameparam/gameparam.parambnd.dcx")
$f = $b.Files | Where-Object Name -like '*\ItemLotParam.param'
$p = [SoulsFormats.PARAM]::Read($f.Bytes)
$def = "$PSScriptRoot/../Smithbox/src/Smithbox.Data/Assets/PARAM/SDT/Defs/ItemLotParam.xml"
$p.ApplyParamdef([SoulsFormats.PARAMDEF]::XmlDeserialize($def))
$lot = $p[70012019]
if (!$lot -or $lot['lotItemId02'].Value -ne 1000 -or $lot['lotItemCategory02'].Value -ne 0x40000000 -or
    $lot['lotItemNum02'].Value -ne 1 -or $lot['getItemFlagId'].Value -ne -1 -or $p[70012020]) {
    throw 'Unsupported Resurrection lot or adjacent award'
}
foreach ($slot in 1..8) {
    $weight = $lot[('lotItemBasePoint{0:D2}' -f $slot)].Value
    if ($weight -ne (1000 * [int]($slot -eq 2))) { throw 'Unexpected item weights' }
}

$id = 16161888
foreach ($file in Get-ChildItem -LiteralPath "$Mods/event" -Filter '*.emevd.dcx') {
    $map = [SoulsFormats.EMEVD]::Read($file.FullName)
    if ($map.Events.ID -contains $id) { throw "Event $id already exists in $file" }
}
$common = [SoulsFormats.EMEVD]::Read("$Mods/event/common.emevd.dcx")
$boot = $common.Events[0]
if ($boot.ID -ne 0 -or $boot.Instructions[-1].Bank -ne 2000 -or $boot.Instructions[-1].ID -ne 0) {
    throw 'Unexpected constructor layout'
}
$raw = [SoulsFormats.DCX+Type]::None
$before = $common.Write($raw)
$event = [SoulsFormats.EMEVD+Event]::new($id, 'Restart')
function Add-Instruction($Target, [int]$Bank, [int]$Index, [int[]]$Words) {
    $data = [byte[]]::new($Words.Length * 4)
    [Buffer]::BlockCopy($Words, 0, $data, 0, $data.Length)
    $Target.Instructions.Add([SoulsFormats.EMEVD+Instruction]::new($Bank, $Index, $data))
}
# Wait directly on MAIN for the player's deathblow effect (16161626).
# No blood buff requirement, inventory query, or temporary emblem.
Add-Instruction $event 4 5 @(0, 10000, 105050, 1, 0x3f800000)
Add-Instruction $event 2003 4 @(70012019)
Add-Instruction $event 1001 1 @(5)
Add-Instruction $event 1000 4 @(1)
$common.Events.Add($event)
Add-Instruction $boot 2000 0 @(0, $id, 0)

# Reopen the compressed output, check the additions, then remove just those
# additions in memory and compare the complete serialized original.
# Use the compression of Resurrection's distributed common.emevd.dcx.
$compression = [SoulsFormats.DCX+Type]::DCX_DFLT_11000_44_9
$bytes = $common.Write($compression)
$check = [SoulsFormats.EMEVD]::Read($bytes)
if ($check.Events[-1].ID -ne $id -or $check.Compression -ne $compression -or
    ![Linq.Enumerable]::SequenceEqual($check.Write($raw), $common.Write($raw))) { throw 'Round trip failed' }
$check.Events.RemoveAt($check.Events.Count - 1)
$init = $check.Events[0].Instructions
$init.RemoveAt($init.Count - 1)
if (![Linq.Enumerable]::SequenceEqual($before, $check.Write($raw))) { throw 'Existing events changed' }
[IO.File]::WriteAllBytes($OutputFile, $bytes)
Write-Output "Verified event $id, lot 70012019, original events preserved."
