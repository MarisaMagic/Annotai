[CmdletBinding()]
param([ValidateRange(1024,49151)][int]$Port = 28994, [switch]$Build, [switch]$Annotation)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Import-Module (Join-Path $PSScriptRoot 'Annotai.psm1') -Force
if ($Build) { & (Join-Path $PSScriptRoot 'build.ps1') }
$binary = Join-Path $root 'opencode\packages\desktop\target\dev-fast\opencode-desktop.exe'
if (-not (Test-Path -LiteralPath $binary)) { throw 'Build the native desktop first: powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build.ps1' }
$arguments = Get-AnnotaiDesktopArguments -Server "http://127.0.0.1:$Port" -Root $root -Annotation:$Annotation
$state = Start-AnnotaiServer -Root $root -Port $Port
try {
    $environment = New-AnnotaiEnvironment -Root $root
    $password = [IO.File]::ReadAllText((Join-Path $root '.runtime\state\server.password')).Trim()
    $environment.OPENCODE_PASSWORD = $password
    $environment.OPENCODE_SERVER_PASSWORD = $password
    $environment.OPENCODE_SERVER_URL = $state.server
    $info = New-AnnotaiProcessInfo -FilePath $binary -Arguments $arguments -WorkingDirectory (Join-Path $root '.runtime\workspaces') -Environment $environment
    $process = [Diagnostics.Process]::Start($info)
    Write-Host "Annotai desktop PID $($process.Id). Close this desktop to stop its private backend."
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) { throw "Desktop exited with code $($process.ExitCode)." }
} finally {
    Stop-AnnotaiServer -Root $root -ExpectedState $state
}
