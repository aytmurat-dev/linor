# Runs the checks required after each Point (-Fast) or Stage (no parameters).
# Stops at the first failure and exits with a non-zero code.
param([switch]$Fast)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Invoke-Step {
    param([string]$Exe, [string[]]$Arguments)
    Write-Host "==> $Exe $($Arguments -join ' ')"
    $global:LASTEXITCODE = 0
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) {
        Write-Host "FAILED ($LASTEXITCODE): $Exe $($Arguments -join ' ')"
        exit $LASTEXITCODE
    }
}

# pnpm package name for a package directory, or $null when it does not exist.
function Get-PnpmName {
    param([string]$Dir)
    $file = Join-Path $root "$Dir/package.json"
    if (-not (Test-Path $file)) { return $null }
    return (Get-Content -Raw -Encoding UTF8 $file | ConvertFrom-Json).name
}

# Cargo package name for a crate directory, or $null when it does not exist.
function Get-CargoName {
    param([string]$Dir)
    $file = Join-Path $root "$Dir/Cargo.toml"
    if (-not (Test-Path $file)) { return $null }
    foreach ($line in Get-Content -Encoding UTF8 $file) {
        if ($line -match '^name\s*=\s*"([^"]+)"') { return $Matches[1] }
    }
    return $null
}

# Tauri embeds the frontend at compile time, so `dist` must exist first.
function Build-MissingDist {
    foreach ($dir in @('apps/student/ui', 'apps/teacher')) {
        $name = Get-PnpmName $dir
        if ($name -and -not (Test-Path (Join-Path $root "$dir/dist"))) {
            Invoke-Step 'pnpm' @('--filter', $name, 'build')
        }
    }
}

function Get-ChangedFiles {
    $files = @()
    foreach ($line in @(git -c core.quotepath=off status --porcelain --untracked-files=all)) {
        if ($line.Length -le 3) { continue }
        # Renames are printed as "old -> new"; both sides count as changed.
        foreach ($path in ($line.Substring(3) -split ' -> ')) { $files += $path.Trim('"') }
    }
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    $files += @(git -c core.quotepath=off diff --name-only HEAD)
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    return @($files | Where-Object { $_ } | Sort-Object -Unique)
}

function Invoke-Full {
    # Nobody sees what a server formats, so there a difference is an error.
    if ($env:CI) { Invoke-Step 'cargo' @('fmt', '--all', '--check') } else { Invoke-Step 'cargo' @('fmt', '--all') }
    Build-MissingDist
    Invoke-Step 'cargo' @('clippy', '--workspace', '--all-targets', '--', '-D', 'warnings')
    Invoke-Step 'cargo' @('test', '--workspace')
    $hasPackages = $false
    foreach ($dir in @('apps/student/ui', 'apps/teacher', 'extension')) {
        if (Get-PnpmName $dir) { $hasPackages = $true }
    }
    if (Get-ChildItem -Path (Join-Path $root 'packages/*/package.json') -ErrorAction SilentlyContinue) {
        $hasPackages = $true
    }
    if ($hasPackages) {
        foreach ($script in @('lint', 'typecheck', 'test')) { Invoke-Step 'pnpm' @('-r', $script) }
    }
}

function Invoke-Fast {
    $changed = Get-ChangedFiles
    $rootFiles = @('Cargo.toml', 'Cargo.lock', 'package.json', 'pnpm-lock.yaml')
    if (@($changed | Where-Object { $rootFiles -contains $_ }).Count -gt 0) {
        Invoke-Full
        return
    }

    $cargoDirs = @()
    $pnpmDirs = @()
    foreach ($file in $changed) {
        if ($file -match '^(crates/[^/]+)/') { $cargoDirs += $Matches[1] }
        elseif ($file -match '^apps/student/ui/src-tauri/') { $cargoDirs += 'apps/student/ui/src-tauri' }
        elseif ($file -match '^apps/teacher/src-tauri/') { $cargoDirs += 'apps/teacher/src-tauri' }
        elseif ($file -match '^apps/student/ui/') { $pnpmDirs += 'apps/student/ui' }
        elseif ($file -match '^apps/teacher/') { $pnpmDirs += 'apps/teacher' }
        elseif ($file -match '^(apps/student/[^/]+)/') { $cargoDirs += $Matches[1] }
        elseif ($file -match '^xtask/') { $cargoDirs += 'xtask' }
        elseif ($file -match '^(packages/[^/]+)/') { $pnpmDirs += $Matches[1] }
        elseif ($file -match '^extension/') { $pnpmDirs += 'extension' }
        elseif ($file -match '^locales/') { $cargoDirs += 'crates/linor-core' }
    }

    Invoke-Step 'cargo' @('fmt', '--all')
    Build-MissingDist
    Invoke-Step 'cargo' @('check', '--workspace', '--all-targets')
    foreach ($dir in @($cargoDirs | Sort-Object -Unique)) {
        $name = Get-CargoName $dir
        if (-not $name) { continue }
        Invoke-Step 'cargo' @('clippy', '-p', $name, '--all-targets', '--', '-D', 'warnings')
        Invoke-Step 'cargo' @('test', '-p', $name)
    }
    foreach ($dir in @($pnpmDirs | Sort-Object -Unique)) {
        $name = Get-PnpmName $dir
        if (-not $name) { continue }
        foreach ($script in @('lint', 'typecheck', 'test')) {
            Invoke-Step 'pnpm' @('--filter', $name, $script)
        }
    }
}

if ($Fast) { Invoke-Fast } else { Invoke-Full }
Write-Host 'OK'
exit 0
