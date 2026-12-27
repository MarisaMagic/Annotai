[CmdletBinding()]
param(
    [ValidateSet('Milestone','Regression')][string]$Scope = 'Milestone',
    [string]$PythonPath,
    [string]$EvidenceDirectory,
    [switch]$PlanOnly
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
Import-Module (Join-Path $root 'scripts/Annotai.psm1') -Force
if (-not $EvidenceDirectory) {
    $EvidenceDirectory = Join-Path $root ('.runtime/verification/annotation/acceptance-' + [guid]::NewGuid().ToString('N'))
}
$EvidenceDirectory = [IO.Path]::GetFullPath($EvidenceDirectory)
# Reserve a NEW directory. Never reuse or clear an existing user's evidence/profile.
if (Test-Path -LiteralPath $EvidenceDirectory) { throw 'EvidenceDirectory already exists; choose a new owned directory.' }
New-Item -ItemType Directory -Path $EvidenceDirectory -ErrorAction Stop | Out-Null
$temp = Join-Path $EvidenceDirectory 'temp'
New-Item -ItemType Directory -Path $temp | Out-Null
$reportPath = Join-Path $EvidenceDirectory 'report.json'
$report = [ordered]@{
    schema_version = 1
    started_utc = [DateTime]::UtcNow.ToString('o')
    finished_utc = $null
    scope = $Scope
    status = 'ACCEPTANCE_BLOCKED'
    milestone_accepted = $false
    exit_code = $null
    model_invoked = $false
    regression = [ordered]@{ status='NOT_RUN'; checks=@() }
    scenarios = @(
        [ordered]@{ id=1; name='Directory and project'; status='BLOCKED'; evidence=@(); gap='Actual native same-basename/project reopen evidence must be reviewed separately.' },
        [ordered]@{ id=2; name='Real natural-language delegation'; status='BLOCKED'; evidence=@(); gap='Requires user-configured private provider/model, image and fee authorization, shipped backend registry and actual LLM session. This script never calls a model.' },
        [ordered]@{ id=3; name='No-model editing'; status='BLOCKED'; evidence=@(); gap='Native browse/draw/class/delete/undo/zoom/pan/reopen/export and physical input evidence required.' },
        [ordered]@{ id=4; name='Delay conflict retry'; status='BLOCKED'; evidence=@(); gap='Native Human protection and reopened rerun evidence required; regression alone is insufficient.' },
        [ordered]@{ id=5; name='Interruption invalid data'; status='BLOCKED'; evidence=@(); gap='Review crash atomicity plus actual native unavailable/recovery evidence.' },
        [ordered]@{ id=6; name='Format roundtrip'; status='BLOCKED'; evidence=@(); gap='Review independent literal-coordinate checker and actual mapped import/export artifacts.' },
        [ordered]@{ id=7; name='Coexistence'; status='BLOCKED'; evidence=@(); gap='Read-only same-run official preservation and normal native launch evidence required; historical baseline mismatch stays open.' }
    )
    gates = @(
        [ordered]@{ id='authorized_llm_and_shipped_registry'; status='BLOCKED'; reason='Not attempted by automated regression; no credential discovery/login/provider installation.' },
        [ordered]@{ id='native_interaction'; status='BLOCKED'; reason='Native evidence is separate from pure suites. Never substitute offscreen for physical OS/IME/picker/performance.' },
        [ordered]@{ id='official_preservation'; status='BLOCKED'; reason='No official state read/reset/stopped by this script; compare authorized read-only evidence separately.' }
    )
    error = $null
}
$exitCode = 3
try {
    if (-not $PlanOnly) {
        if (-not $PythonPath -or -not [IO.Path]::IsPathRooted($PythonPath) -or -not (Test-Path -LiteralPath $PythonPath -PathType Leaf)) {
            throw 'PythonPath must explicitly name an existing authorized absolute interpreter; no auto-detection, installation or PATH fallback.'
        }
        $environment = New-AnnotaiEnvironment -Root $root
        $environment.TEMP = $temp
        $environment.TMP = $temp
        $powershell = Join-Path $PSHOME 'powershell.exe'
        if (-not (Test-Path -LiteralPath $powershell)) { $powershell = Join-Path $PSHOME 'pwsh.exe' }
        $commands = @(
            @{ name='core'; file=$powershell; args=@('-NoProfile','-ExecutionPolicy','Bypass','-File',(Join-Path $root 'scripts/annotation.ps1'),'-Action','Test') },
            @{ name='gui'; file=$powershell; args=@('-NoProfile','-ExecutionPolicy','Bypass','-File',(Join-Path $root 'scripts/annotation.ps1'),'-Action','TestGui') },
            @{ name='scripts'; file=$PythonPath; args=@('-I','-B','-m','unittest','discover','-s','tests/annotation','-p','*_test.py','-v') },
            @{ name='wrapper'; file=$powershell; args=@('-NoProfile','-ExecutionPolicy','Bypass','-File',(Join-Path $PSScriptRoot 'core-wrapper.tests.ps1')) },
            @{ name='launcher'; file=$powershell; args=@('-NoProfile','-ExecutionPolicy','Bypass','-File',(Join-Path $PSScriptRoot 'launcher.tests.ps1')) },
            @{ name='isolation'; file=$powershell; args=@('-NoProfile','-ExecutionPolicy','Bypass','-File',(Join-Path $root 'tests/isolation.tests.ps1')) },
            @{ name='acceptance_contract'; file=$powershell; args=@('-NoProfile','-ExecutionPolicy','Bypass','-File',(Join-Path $PSScriptRoot 'acceptance.tests.ps1')) }
        )
        $report.regression.status = 'RUNNING'
        foreach ($command in $commands) {
            $started = [DateTime]::UtcNow
            $info = New-AnnotaiProcessInfo -FilePath $command.file -Arguments $command.args -WorkingDirectory $root -Environment $environment
            $info.RedirectStandardOutput = $true
            $info.RedirectStandardError = $true
            $process = [Diagnostics.Process]::Start($info)
            $stdout = $process.StandardOutput.ReadToEndAsync()
            $stderr = $process.StandardError.ReadToEndAsync()
            try {
                # Read asynchronously to avoid pipe deadlock. A timeout fails closed;
                # never kill arbitrary processes or stop an existing desktop/service.
                if (-not $process.WaitForExit(600000)) { throw "Owned $($command.name) suite exceeded 10 minutes; inspect its still-running process before retrying." }
                $outName = $command.name + '.stdout.txt'
                $errName = $command.name + '.stderr.txt'
                [IO.File]::WriteAllText((Join-Path $EvidenceDirectory $outName), $stdout.Result)
                [IO.File]::WriteAllText((Join-Path $EvidenceDirectory $errName), $stderr.Result)
                $state = if ($process.ExitCode -eq 0) { 'PASS' } else { 'FAIL' }
                $report.regression.checks += [ordered]@{ name=$command.name; status=$state; exit_code=$process.ExitCode; executable=$command.file; arguments=$command.args; stdout=$outName; stderr=$errName; duration_seconds=([DateTime]::UtcNow-$started).TotalSeconds }
                Write-Host "$($command.name): $state (exit $($process.ExitCode))"
            } finally { $process.Dispose() }
        }
        if (@($report.regression.checks | Where-Object { $_.status -ne 'PASS' }).Count) {
            $report.regression.status = 'FAIL'
            $report.status = 'FAIL'
            $exitCode = 1
        } else {
            $report.regression.status = 'PASS'
            foreach ($scenario in $report.scenarios) {
                if ($scenario.id -ne 2) { $scenario.status = 'PARTIAL'; $scenario.evidence = @('Regression logs only; not native/physical acceptance.') }
            }
            if ($Scope -eq 'Regression') { $report.status = 'REGRESSION_PASS_ONLY'; $exitCode = 0 }
        }
    }
} catch {
    $report.error = $_.Exception.Message
    $report.regression.status = 'FAIL'
    $report.status = 'FAIL'
    $exitCode = 1
} finally {
    $report.finished_utc = [DateTime]::UtcNow.ToString('o')
    $report.exit_code = $exitCode
    [IO.File]::WriteAllText($reportPath, ($report | ConvertTo-Json -Depth 12))
}
Write-Host "Report: $reportPath"
Write-Host "$($report.status); milestone_accepted=false; exit=$exitCode. Native/authorized LLM/preservation gates are NOT implied by regression."
exit $exitCode
