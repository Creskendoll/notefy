#!/usr/bin/env pwsh
# Finds Git Bash (WSL bash has no distro on this machine) and runs check-isolation.sh.

$candidates = @(
    "$env:ProgramFiles\Git\bin\bash.exe",
    "${env:ProgramFiles(x86)}\Git\bin\bash.exe",
    "$env:LOCALAPPDATA\Programs\Git\bin\bash.exe"
)
$git = (Get-Command git -ErrorAction SilentlyContinue).Source
if ($git) {
    $candidates += Join-Path (Split-Path $git -Parent) '..\bin\bash.exe'
}

$bash = $candidates | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
$where = Get-Command where.exe -ErrorAction SilentlyContinue
if (-not $bash -and $where) {
    $bash = & $where.Source bash.exe 2>$null |
        Where-Object { $_ -and $_ -notmatch '\\Windows\\(System32|WindowsApps)\\' } |
        Select-Object -First 1
}

if (-not $bash) {
    [Console]::Error.WriteLine('check-isolation.ps1: Git Bash not found; install Git for Windows or run scripts/check-isolation.sh from a Linux CI job')
    exit 1
}

& $bash (Join-Path $PSScriptRoot 'check-isolation.sh')
exit $LASTEXITCODE
