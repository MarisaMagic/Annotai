[CmdletBinding()]
param([switch]$RequireRunning)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Import-Module (Join-Path $PSScriptRoot 'Annotai.psm1') -Force
& (Join-Path $root 'tests\isolation.tests.ps1')
$baselineFile = Join-Path $root '.runtime\verification\official-baseline.json'
if (Test-Path $baselineFile) {
    $baseline = Get-Content -LiteralPath $baselineFile -Raw | ConvertFrom-Json
    if ((Get-Command opencode).Source -ne $baseline.command) { throw 'Official CLI command resolution changed.' }
    foreach ($entry in $baseline.files) {
        if ((Get-FileHash -LiteralPath $entry.path -Algorithm SHA256).Hash -ne $entry.hash) { throw "Official file changed since baseline: $($entry.path). Check whether the official application itself changed it." }
    }
    Write-Host 'Official CLI resolution, service registration and baseline configuration hashes are unchanged.'
} else { throw 'Official preservation baseline is missing. Run scripts/capture-baseline.ps1 before setup; preservation has not been verified.' }
$state = Get-AnnotaiServerState -Root $root
if ($state -and (Test-AnnotaiOwnedProcess -Root $root -State $state)) {
    $headers = Get-AnnotaiAuthHeaders -Root $root
    $health = Invoke-RestMethod -Uri "$($state.server)/api/info" -Headers $headers -TimeoutSec 5
    $port = ([Uri]$state.server).Port
    $socket = Get-NetTCPConnection -LocalPort $port -State Listen
    if ($socket.OwningProcess -notcontains $state.pid) { throw 'Backend listener ownership does not match the private CLI.' }
    if ($socket.LocalAddress -contains '0.0.0.0' -or $socket.LocalAddress -contains '::') { throw 'Backend is exposed beyond loopback.' }
    $unauthenticated = $false
    try { Invoke-WebRequest -UseBasicParsing -Uri "$($state.server)/api/info" -TimeoutSec 5 | Out-Null; $unauthenticated = $true } catch { if ($_.Exception.Response.StatusCode.value__ -ne 401) { throw } }
    if ($unauthenticated) { throw 'Private API accepted an unauthenticated request.' }
    $environment = New-AnnotaiEnvironment -Root $root
    $info = New-AnnotaiProcessInfo -FilePath (Get-AnnotaiCli -Root $root) -Arguments @('debug','paths') -WorkingDirectory (Join-Path $root '.runtime\workspaces') -Environment $environment
    $info.RedirectStandardOutput = $true
    $process = [Diagnostics.Process]::Start($info)
    $paths = $process.StandardOutput.ReadToEnd()
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) { throw 'Private CLI debug paths failed.' }
    foreach ($line in ($paths -split '\r?\n' | Where-Object { $_.Trim() })) {
        $parts = $line.Trim() -split '\s+',2
        if ($parts.Count -ne 2 -or -not $parts[1].StartsWith((Join-Path $root '.runtime'),[StringComparison]::OrdinalIgnoreCase)) { throw "CLI path is not isolated: $line" }
    }
    Write-Host $paths
    Write-Host "Private backend authenticated, loopback-only, PID $($state.pid), endpoint $($state.server)."
} elseif ($RequireRunning) { throw 'No owned Annotai backend is running.' }
else { Write-Host 'No private backend is running; runtime checks were not performed.' }
