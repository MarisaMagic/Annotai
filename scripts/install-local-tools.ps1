[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$tools = Join-Path $root '.tools'
$downloads = Join-Path $tools 'downloads'
New-Item -ItemType Directory -Force $downloads | Out-Null
Write-Host 'Preparing private PowerShell, Bun, OpenCode CLI and Rust. Downloads may take several minutes.'

function Get-Download([string]$Url, [string]$Destination, [string]$Sha256 = '') {
    if (-not (Test-Path -LiteralPath $Destination)) {
        Write-Host "Downloading $([IO.Path]::GetFileName($Destination))"
        & (Join-Path $env:SystemRoot 'System32\curl.exe') --fail --location --silent --show-error --retry 2 --connect-timeout 30 --max-time 900 --output "$Destination.partial" $Url
        if ($LASTEXITCODE -ne 0) { throw "Download failed: $Url" }
        Move-Item -LiteralPath "$Destination.partial" -Destination $Destination
    }
    if ($Sha256 -and (Get-FileHash -LiteralPath $Destination -Algorithm SHA256).Hash -ne $Sha256) {
        throw "SHA256 verification failed: $Destination"
    }
}

$pwshZip = Join-Path $downloads 'PowerShell-7.7.1-win-x64.zip'
Get-Download 'https://github.com/PowerShell/PowerShell/releases/download/v7.7.1/PowerShell-7.7.1-win-x64.zip' $pwshZip '8f4c3878c8da9a5a599c23294fd585ab3c4269a4ec140cf18b7904cdca132a48'
$pwshDir = Join-Path $tools 'powershell'
if (-not (Test-Path (Join-Path $pwshDir 'pwsh.exe'))) { Expand-Archive -LiteralPath $pwshZip -DestinationPath $pwshDir }

$bunZip = Join-Path $downloads 'bun-windows-x64-1.4.4.zip'
Get-Download 'https://github.com/oven-sh/bun/releases/download/bun-v1.4.4/bun-windows-x64.zip' $bunZip 'cd2c0fccc78f3ede1f50ca827a15f063eda13d4d150a3d0674f4f6e323d864a5'
$bunDir = Join-Path $tools 'bun'
if (-not (Test-Path (Join-Path $bunDir 'bun-windows-x64\bun.exe'))) { Expand-Archive -LiteralPath $bunZip -DestinationPath $bunDir }
$bunVersion = & (Join-Path $bunDir 'bun-windows-x64\bun.exe') --version
if ($bunVersion -ne '1.4.4') { throw "Unexpected private Bun version: $bunVersion" }

$cliZip = Join-Path $downloads 'opencode-windows-x64-2.6.4.zip'
Get-Download 'https://github.com/anomalyco/opencode/releases/download/v2.6.4/opencode-windows-x64.zip' $cliZip '7c4144022253c815081f220c9a41ec1dd0177f731b3c82a433d581aea9d7b760'
$cliDir = Join-Path $root '.runtime\bin'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [IO.Compression.ZipFile]::OpenRead($cliZip)
try {
    $entry = $archive.Entries | Where-Object FullName -EQ 'opencode.exe' | Select-Object -First 1
    if (-not $entry) { throw 'Verified CLI archive does not contain opencode.exe.' }
    $stream = $entry.Open()
    $sha = [Security.Cryptography.SHA256]::Create()
    try { $expectedCli = [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-','') } finally { $sha.Dispose(); $stream.Dispose() }
    $cliPath = Join-Path $cliDir 'opencode.exe'
    if (-not (Test-Path $cliPath) -or (Get-FileHash $cliPath -Algorithm SHA256).Hash -ne $expectedCli) {
        $stateFile = Join-Path $root '.runtime\state\launcher.json'
        if (Test-Path $stateFile) { throw 'Stop the private backend before replacing its CLI.' }
        Expand-Archive -LiteralPath $cliZip -DestinationPath $cliDir -Force
    }
} finally { $archive.Dispose() }

$rustupInit = Join-Path $downloads 'rustup-init.exe'
Get-Download 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe' $rustupInit
$rustupHash = Join-Path $downloads 'rustup-init.exe.sha256'
Get-Download 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe.sha256' $rustupHash
$expectedRustupHash = ((Get-Content -LiteralPath $rustupHash -Raw).Trim() -split '\s+')[0]
if ((Get-FileHash -LiteralPath $rustupInit -Algorithm SHA256).Hash -ne $expectedRustupHash) { throw 'Rustup SHA256 verification failed.' }
$env:CARGO_HOME = Join-Path $tools 'cargo'
$env:RUSTUP_HOME = Join-Path $tools 'rustup'
if (-not (Test-Path (Join-Path $env:CARGO_HOME 'bin\rustup.exe'))) {
    & $rustupInit -y --no-modify-path --profile minimal --default-toolchain 1.99.1 --component rustfmt,clippy
    if ($LASTEXITCODE -ne 0) { throw 'Project-local Rust installation failed.' }
}
& (Join-Path $env:CARGO_HOME 'bin\rustup.exe') toolchain install 1.99.1 --profile minimal --component rustfmt,clippy
if ($LASTEXITCODE -ne 0) { throw 'Pinned Rust toolchain verification/installation failed.' }
Write-Host 'Project-local tools prepared. No persistent PATH changes were made.'
