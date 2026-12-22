<#
.SYNOPSIS
  苇名流·左右侧身 增量安装驱动（独立于复兴/其它 Mod）。

.DESCRIPTION
  在当前生效的 mods 目录上叠加侧身资源。AshinaStep.exe 会读取该目录中已存在的
  同名文件（即其它 Mod 覆盖后的版本），在其基础上追加侧身动画/事件/行为/脚本再写回，
  等价于"在其它 Mod 上层合并"。目录里没有对应文件时则基于原版内嵌资源追加。
  全过程先 --check 只读预检，通过后 --apply 增量写入；失败自动回滚并留存备份。

.PARAMETER Action
  install  预检→确认→增量写入（默认）
  check    仅只读预检，不写任何文件
  detect   仅报告路径与基座识别结果
  remove   从 BI-step-backup 最近一次备份还原（写回原文件并移除新增文件）

.PARAMETER GameDir
  游戏目录（含 sekiro.exe）。缺省时自动探测。
.PARAMETER ModsDir
  生效的 mods 目录。缺省时从 modengine.ini 的 modOverrideDirectory 解析。
.PARAMETER Yes
  跳过确认直接执行。

.EXAMPLE
  .\AshinaStep-Install.ps1
  .\AshinaStep-Install.ps1 -Action check
  .\AshinaStep-Install.ps1 -Action remove -Yes
#>
[CmdletBinding()]
param(
    [ValidateSet('install', 'check', 'detect', 'remove')]
    [string]$Action = 'install',

    [string]$GameDir,
    [string]$ModsDir,
    [switch]$Yes
)

$ErrorActionPreference = 'Stop'

function Write-Step([string]$m) { Write-Host "• $m" -ForegroundColor Cyan }
function Write-Ok([string]$m)   { Write-Host "[OK] $m" -ForegroundColor Green }
function Write-Warn([string]$m) { Write-Host "[!] $m" -ForegroundColor Yellow }
function Write-Err([string]$m)  { Write-Host "[X] $m" -ForegroundColor Red }

# ---- 1. 定位游戏目录 ----
if (-not $GameDir) {
    $candidates = @()
    if ($PSScriptRoot -and (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'sekiro.exe'))) { $candidates += $PSScriptRoot }
    $candidates += @(
        (Join-Path $env:ProgramFiles 'Steam\steamapps\common\Sekiro'),
        (Join-Path ${env:ProgramFiles(x86)} 'Steam\steamapps\common\Sekiro'),
        'D:\game\steam\steamapps\common\Sekiro',
        'C:\game\steam\steamapps\common\Sekiro'
    )
    foreach ($c in $candidates) {
        if ($c -and (Test-Path -LiteralPath (Join-Path $c 'sekiro.exe'))) { $GameDir = $c; break }
    }
}
if (-not $GameDir -or -not (Test-Path -LiteralPath (Join-Path $GameDir 'sekiro.exe'))) {
    Write-Err "未找到 sekiro.exe，请用 -GameDir 指定游戏目录后重试。"
    exit 1
}
$GameDir = [System.IO.Path]::GetFullPath($GameDir)
Write-Step "游戏目录: $GameDir"

# ---- 2. 定位 AshinaStep.exe ----
$exe = Join-Path $GameDir 'AshinaStep.exe'
if (-not (Test-Path -LiteralPath $exe) -and $PSScriptRoot -and (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'AshinaStep.exe'))) {
    $exe = Join-Path $PSScriptRoot 'AshinaStep.exe'
}
if (-not (Test-Path -LiteralPath $exe)) { Write-Err "未找到 AshinaStep.exe，请把它放到游戏目录后再运行。"; exit 1 }
$exe = [System.IO.Path]::GetFullPath($exe)
Write-Step "工具:     $exe"

# ---- 3. 解析生效的 mods 目录 ----
if (-not $ModsDir) {
    $ini = Join-Path $GameDir 'modengine.ini'
    if (Test-Path -LiteralPath $ini) {
        $hit = Select-String -Path $ini -Pattern '^\s*modOverrideDirectory\s*=\s*"?(.+?)"?\s*$' | Select-Object -First 1
        if ($hit) {
            $rel = $hit.Matches[0].Groups[1].Value.Trim().TrimStart([char[]]@('\', '/'))
            if ($rel) { $ModsDir = Join-Path $GameDir $rel }
        }
    }
    if (-not $ModsDir) { $ModsDir = Join-Path $GameDir 'mods' }
}
$ModsDir = [System.IO.Path]::GetFullPath($ModsDir)
Write-Step "Mods 目录: $ModsDir"

# ---- 4. 基座识别（仅提示，不影响写入）----
function Get-BaseInfo {
    if (-not (Test-Path -LiteralPath $ModsDir)) { return "目录尚不存在，将基于原版内嵌资源新建" }
    $revival = $false
    foreach ($f in 'README.md', '1.16.1 patchnotes.txt') {
        if (Test-Path -LiteralPath (Join-Path $ModsDir $f)) { $revival = $true; break }
    }
    $hasC0 = Test-Path -LiteralPath (Join-Path $ModsDir 'chr\c0000.anibnd.dcx')
    if ($revival)    { return "检测到复兴 Mod 特征：将在复兴资源上层合并侧身" }
    if ($hasC0)      { return "检测到其它 Mod 的 c0000 资源：将在其上层合并侧身" }
    return "未检测到 c0000 资源：基于原版内嵌资源新建"
}

if ($Action -eq 'detect') {
    Write-Ok "基座: $(Get-BaseInfo)"
    exit 0
}

# ---- 5. 还原分支 ----
if ($Action -eq 'remove') {
    if (Get-Process -Name sekiro -ErrorAction SilentlyContinue) { Write-Err "请先完全退出游戏再还原。"; exit 1 }
    $backupRoot = Join-Path $GameDir 'BI-step-backup'
    if (-not (Test-Path -LiteralPath $backupRoot)) { Write-Err "没有备份目录 BI-step-backup，无法还原。"; exit 1 }
    $latest = Get-ChildItem -LiteralPath $backupRoot -Directory | Sort-Object Name -Descending | Select-Object -First 1
    if (-not $latest) { Write-Err "备份目录为空，无法还原。"; exit 1 }
    $targetTxt = Join-Path $latest.FullName 'target.txt'
    if (-not (Test-Path -LiteralPath $targetTxt)) { Write-Err "备份缺少 target.txt，无法确定还原目标。"; exit 1 }
    $target = (Get-Content -LiteralPath $targetTxt -Raw).Trim()
    Write-Step "最近备份: $($latest.Name) -> $target"
    if (-not $Yes) {
        $ans = Read-Host "将用该备份还原（写回原文件并移除新增文件），确认？(Y/N)"
        if ($ans -notmatch '^[Yy]') { Write-Warn "已取消。"; exit 0 }
    }
    # 5.1 写回被覆盖的原文件
    Get-ChildItem -LiteralPath $latest.FullName -Recurse -File |
        Where-Object { $_.Name -ne 'new-files.txt' -and $_.Name -ne 'target.txt' } |
        ForEach-Object {
            $rel = $_.FullName.Substring($latest.FullName.Length + 1)
            $dst = Join-Path $target $rel
            New-Item -ItemType Directory -Path (Split-Path -Parent $dst) -Force | Out-Null
            Copy-Item -LiteralPath $_.FullName -Destination $dst -Force
            Write-Step "已还原: $rel"
        }
    # 5.2 移除新增文件
    $nf = Join-Path $latest.FullName 'new-files.txt'
    if (Test-Path -LiteralPath $nf) {
        foreach ($rel in (Get-Content -LiteralPath $nf)) {
            if (-not $rel.Trim()) { continue }
            $dst = Join-Path $target $rel.Trim()
            if (Test-Path -LiteralPath $dst) { Remove-Item -LiteralPath $dst -Force; Write-Step "已移除新增: $($rel.Trim())" }
        }
    }
    Write-Ok "还原完成（备份保留在 $backupRoot）"
    exit 0
}

# ---- 6. 只读预检 ----
& $exe --check $GameDir $ModsDir
if ($LASTEXITCODE -ne 0) {
    Write-Err "预检失败（见上方 Stopped 信息），未写入任何文件。"
    exit 1
}
Write-Ok "预检通过"

if ($Action -eq 'check') { Write-Ok "仅预检，未写入。"; exit 0 }

# ---- 7. 增量写入 ----
if (Get-Process -Name sekiro -ErrorAction SilentlyContinue) { Write-Err "请先完全退出游戏再写入。"; exit 1 }
Write-Step "基座: $(Get-BaseInfo)"
if (-not $Yes) {
    $ans = Read-Host "确认对 $ModsDir 增量写入侧身？(Y/N)"
    if ($ans -notmatch '^[Yy]') { Write-Warn "已取消，未写入。"; exit 0 }
}
& $exe --apply $GameDir $ModsDir
if ($LASTEXITCODE -ne 0) {
    Write-Err "写入失败并已自动回滚，未留下改动。详见 battle_instinct_step.log。"
    exit 1
}
Write-Ok "侧身已增量写入 $ModsDir，原文件备份于 BI-step-backup。"
Write-Warn "若之后其它 Mod 再次覆盖这些文件，请重跑本脚本以重新叠加侧身。"
exit 0
