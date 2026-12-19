[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Import-Module (Join-Path $root 'scripts\Annotai.psm1') -Force
if (Get-AnnotaiServerState -Root $root) { throw 'Run this check with Annotai stopped; it will not disturb an existing instance.' }
$powershell = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$processes = @()
$stateA = $null
$stateB = $null
try {
    # Two simultaneous launches must not leave two private backends or corrupt credentials.
    foreach ($port in @(28994,28996)) {
        $child = Start-Process -FilePath $powershell -ArgumentList @('-NoProfile','-ExecutionPolicy','Bypass','-File',('"' + (Join-Path $root 'scripts\serve.ps1') + '"'),'-Port',"$port") -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $root ".runtime\verification\concurrent-$port.out") -RedirectStandardError (Join-Path $root ".runtime\verification\concurrent-$port.err")
        $null = $child.Handle
        $processes += $child
    }
    foreach ($process in $processes) {
        if (-not $process.WaitForExit(120000)) { throw 'Concurrent server launch did not finish in time.' }
    }
    $succeeded = @($processes | Where-Object ExitCode -EQ 0)
    if ($succeeded.Count -ne 1) { Get-Content (Join-Path $root '.runtime\verification\concurrent-*.err'); throw "Expected exactly one successful concurrent start, got $($succeeded.Count)." }
    $stateA = Get-AnnotaiServerState -Root $root
    if (-not $stateA -or -not (Test-AnnotaiOwnedProcess -Root $root -State $stateA)) { throw 'Concurrent starts did not leave a tracked owned backend.' }
    Invoke-RestMethod "$($stateA.server)/api/info" -Headers (Get-AnnotaiAuthHeaders -Root $root) -TimeoutSec 5 | Out-Null
    Write-Host 'PASS: concurrent launches preserve exactly one authenticated owned backend.'
    Stop-AnnotaiServer -Root $root -ExpectedState $stateA
    $stateB = Start-AnnotaiServer -Root $root -Port 28994
    Stop-AnnotaiServer -Root $root -ExpectedState $stateA
    if (-not (Test-AnnotaiOwnedProcess -Root $root -State $stateB)) { throw 'An older launcher stopped the replacement backend.' }
    Invoke-RestMethod "$($stateB.server)/api/info" -Headers (Get-AnnotaiAuthHeaders -Root $root) -TimeoutSec 5 | Out-Null
    Write-Host 'PASS: cleanup from an older launcher leaves a newer backend untouched.'
    Stop-AnnotaiServer -Root $root -ExpectedState $stateB
    # A locked publication file forces a real filesystem failure after Process.Start.
    $pending = Join-Path $root '.runtime\state\launcher.json.pending'
    $lock = [IO.File]::Open($pending,[IO.FileMode]::OpenOrCreate,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
    try {
        $failed = $false
        try { Start-AnnotaiServer -Root $root -Port 28994 | Out-Null } catch { $failed = $true }
        if (-not $failed) { throw 'State publication failure was not surfaced.' }
        $privateCli = Get-AnnotaiCli -Root $root
        $orphans = @(Get-CimInstance Win32_Process -Filter "Name='opencode.exe'" | Where-Object ExecutablePath -EQ $privateCli)
        if ($orphans.Count -gt 0 -or (Get-AnnotaiServerState -Root $root)) { throw 'State publication failure left an untracked private backend.' }
        Write-Host 'PASS: post-spawn state publication failure cleans up the private process.'
    } finally { $lock.Dispose(); Remove-Item -LiteralPath $pending -ErrorAction SilentlyContinue }
} finally {
    Stop-AnnotaiServer -Root $root
}
Write-Host 'Lifecycle acceptance passed.'
