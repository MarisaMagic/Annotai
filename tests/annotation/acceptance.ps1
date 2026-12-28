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
. (Join-Path $PSScriptRoot 'owned-process.ps1')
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
        $PythonPath = Resolve-AnnotationExecutablePath $PythonPath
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
            @{ name='acceptance_contract'; file=$powershell; args=@('-NoProfile','-ExecutionPolicy','Bypass','-File',(Join-Path $PSScriptRoot 'acceptance.tests.ps1')) },
            @{ name='owned_process'; file=$powershell; args=@('-NoProfile','-ExecutionPolicy','Bypass','-File',(Join-Path $PSScriptRoot 'owned-process.tests.ps1')) }
        )
        $report.regression.status = 'RUNNING'
        foreach ($command in $commands) {
            $record = [ordered]@{ name=$command.name; executable=$command.file; arguments=$command.args }
            # Register before starting; helper persists RUNNING and suspended PID/birth
            # before resume, so startup/timeout failures never disappear from evidence.
            $report.regression.checks += $record
            $result = Invoke-AnnotationOwnedProcess -Record $record -WorkingDirectory $root -Environment $environment -LogDirectory $EvidenceDirectory -Persist {
                [IO.File]::WriteAllText($reportPath, ($report | ConvertTo-Json -Depth 12))
            }
            Write-Host "$($command.name): $($result.status) ($($result.reason), exit $($result.exit_code))"
        }
        $outcome = Get-AnnotationAcceptanceOutcome -Scope $Scope -Checks $report.regression.checks
        $report.status = $outcome.status
        $exitCode = $outcome.exit_code
        if ($outcome.status -eq 'FAIL') {
            $report.regression.status = 'FAIL'
        } else {
            $report.regression.status = 'PASS'
            foreach ($scenario in $report.scenarios) {
                if ($scenario.id -ne 2) { $scenario.status = 'PARTIAL'; $scenario.evidence = @('Regression logs only; not native/physical acceptance.') }
            }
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
