[CmdletBinding()]
param([ValidateSet('Build','Test','TestGui','TestExample')][string]$Action = 'Build', [string]$TestName)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($Action -in @('TestGui','TestExample')) {
    if ($TestName) { throw '-TestName is only valid with -Action Test.' }
    $root = Split-Path $PSScriptRoot -Parent
    $bun = Join-Path $root '.tools\bun\bun-windows-x64\bun.exe'
    if (-not (Test-Path -LiteralPath $bun -PathType Leaf)) { throw 'Private Bun is missing; PATH fallback is prohibited.' }
    $modules = if($Action -eq 'TestExample') { @('example.test.js') } else { @('viewport.js','interaction.test.js','bridge.test.js','actions.test.js','recovery.test.js','tools.test.js','workbench.test.js','navigation.test.js','follow.test.js','localization.test.js','project-entry.test.js','performance.test.js') }
    foreach ($module in $modules) {
        $file = Join-Path $root "tests\annotation\$module"
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "GUI test module missing: $module" }
        & $bun $file
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
    exit 0
}
if ($TestName -and $Action -ne 'Test') { throw '-TestName is only valid with -Action Test.' }
$root = Split-Path $PSScriptRoot -Parent
Import-Module (Join-Path $PSScriptRoot 'Annotai.psm1') -Force
$core = Join-Path $root 'annotation\core'
$cargo = Join-Path $root '.tools\cargo\bin\cargo.exe'
if (-not (Test-Path -LiteralPath $cargo -PathType Leaf)) { throw 'Private Cargo is missing. Run scripts/install-local-tools.ps1. PATH fallback is prohibited.' }
$environment = New-AnnotaiEnvironment -Root $root
$environment.CARGO_TARGET_DIR = Join-Path $root '.runtime\annotation-core\target'
$environment.CARGO_BUILD_JOBS = '4'
# Only build prerequisites: do not create an OpenCode profile or initialize a DB.
New-Item -ItemType Directory -Force -Path $environment.TEMP | Out-Null
$cargoArguments = if ($Action -eq 'Build') { @('build','--locked','--bin','annotai-core') } else { @('test','--locked') }
if ($TestName) { $cargoArguments += @('--test',$TestName) }
$info = New-AnnotaiProcessInfo -FilePath $cargo -Arguments $cargoArguments -WorkingDirectory $core -Environment $environment
$process = [Diagnostics.Process]::Start($info)
try {
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) { exit $process.ExitCode }
} finally { $process.Dispose() }
if ($Action -eq 'Build') {
    $binary = Join-Path $environment.CARGO_TARGET_DIR 'debug\annotai-core.exe'
    if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) { throw 'Core build did not produce the expected private binary.' }
    Write-Host "Built: $binary"
}
