[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Import-Module (Join-Path $PSScriptRoot 'Annotai.psm1') -Force
$desktop = Join-Path $root 'opencode\packages\desktop'
$cargo = Join-Path $root '.tools\cargo\bin\cargo.exe'
if (-not (Test-Path $cargo)) { throw 'Private Cargo is missing. Run scripts/install-local-tools.ps1.' }
if (-not (Test-Path (Join-Path $desktop 'Cargo.toml'))) { throw 'Pinned upstream desktop source is missing.' }
$environment = New-AnnotaiEnvironment -Root $root
$environment.OPENCODE_RUNE_WINDOW_TITLE = 'Annotai'
$environment.OPENCODE_RUNE_BUNDLE_ID = 'ai.annotai.desktop'
$environment.OPENCODE_RUNE_BUILD_CHANNEL = 'local'
$environment.OPENCODE_RUNE_URL_SCHEME = 'annotai'
$environment.OPENCODE_RUNE_BUNDLE_I18N = '1'
$environment.CARGO_BUILD_JOBS = '4'
# Respect upstream desktop working-directory policy and use its lightweight dev profile.
$info = New-AnnotaiProcessInfo -FilePath $cargo -Arguments @('build','--locked','--profile','dev-fast','-p','opencode-desktop','--no-default-features','--features','knobs') -WorkingDirectory $desktop -Environment $environment
$process = [Diagnostics.Process]::Start($info)
$process.WaitForExit()
if ($process.ExitCode -ne 0) { throw "Desktop build failed ($($process.ExitCode))." }
$binary = Join-Path $desktop 'target\dev-fast\opencode-desktop.exe'
if (-not (Test-Path -LiteralPath $binary)) { throw 'Build succeeded but expected binary was not produced; inspect Cargo target-dir.' }
Write-Host "Built: $binary"
