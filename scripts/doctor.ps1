[CmdletBinding()]
param([switch]$PrerequisitesOnly)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$checks = [ordered]@{
    'Pinned source' = (Test-Path (Join-Path $root 'opencode\packages\desktop\Cargo.toml'))
    'Private CLI' = (Test-Path (Join-Path $root '.runtime\bin\opencode.exe'))
    'Private Bun' = (Test-Path (Join-Path $root '.tools\bun\bun-windows-x64\bun.exe'))
    'Private PowerShell 7' = (Test-Path (Join-Path $root '.tools\powershell\pwsh.exe'))
    'Private Rust' = (Test-Path (Join-Path $root '.tools\cargo\bin\rustc.exe'))
    'Desktop binary' = (Test-Path (Join-Path $root 'opencode\packages\desktop\target\dev-fast\opencode-desktop.exe'))
}
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vs = if (Test-Path $vswhere) { & $vswhere -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath }
$checks['MSVC C++ tools'] = [bool]$vs
if ($PrerequisitesOnly) { $checks.Remove('Desktop binary') }
$checks.GetEnumerator() | ForEach-Object { [pscustomobject]@{ Check = $_.Key; Ready = $_.Value } } | Format-Table -AutoSize
if ($checks.Values -contains $false) { exit 1 }
