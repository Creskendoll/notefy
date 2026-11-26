# Build the VST3/CLAP bundles into the project's builds folder.
# Use -Install to also copy Notefy.vst3 into the system VST3 folder for FL Studio.
param([switch]$Install)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

if ($Install -and -not ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Installing to Program Files requires running this script as Administrator.'
}

# Make cl.exe/link.exe available when not running from a Developer prompt.
$vcvars = Get-ChildItem "$env:ProgramFiles\Microsoft Visual Studio\2022\*\VC\Auxiliary\Build\vcvars64.bat",
    "${env:ProgramFiles(x86)}\Microsoft Visual Studio\2019\*\VC\Auxiliary\Build\vcvars64.bat",
    "${env:ProgramFiles(x86)}\Microsoft Visual Studio\2017\*\VC\Auxiliary\Build\vcvars64.bat" `
    -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName
if ($vcvars) {
    cmd /c "`"$vcvars`" >nul && set" | ForEach-Object {
        if ($_ -match '^([^=]+)=(.*)$') { [Environment]::SetEnvironmentVariable($Matches[1], $Matches[2]) }
    }
}

Push-Location $root
try {
    cargo xtask bundle notefy-plugin --release
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    $dest = Join-Path $root 'builds'
    if (Test-Path $dest) { Remove-Item $dest -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    Copy-Item -Path (Join-Path $root 'target\bundled\*') -Destination $dest -Recurse -Force
    Write-Host "Bundles copied to $dest"

    if ($Install) {
        $vst3Dir = Join-Path $env:CommonProgramFiles 'VST3'
        New-Item -ItemType Directory -Force -Path $vst3Dir | Out-Null
        $target = Join-Path $vst3Dir 'Notefy.vst3'
        if (Test-Path $target) { Remove-Item $target -Recurse -Force }
        Copy-Item -Path (Join-Path $dest 'Notefy.vst3') -Destination $vst3Dir -Recurse -Force
        Write-Host "Installed Notefy.vst3 to $vst3Dir"
    }
}
finally {
    Pop-Location
}
