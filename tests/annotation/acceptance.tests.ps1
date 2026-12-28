$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
Import-Module (Join-Path $root 'scripts/Annotai.psm1') -Force
. (Join-Path $PSScriptRoot 'owned-process.ps1')
$parent = Join-Path $root ('.runtime/verification/annotation/acceptance-tests-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $parent -Force | Out-Null
$checks = 0
$runs = 0
function Check([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw "FAIL: $Message" }
    $script:checks++
    Write-Host "PASS: $Message"
}
function Run([string]$Leaf, [string[]]$Extra = @()) {
    $destination = Join-Path $parent $Leaf
    $environment = New-AnnotaiEnvironment -Root $parent
    New-Item -ItemType Directory -Force -Path $environment.TEMP | Out-Null
    $args = @('-NoProfile','-ExecutionPolicy','Bypass','-File',(Join-Path $PSScriptRoot 'acceptance.ps1'),'-EvidenceDirectory',$destination) + $Extra
    $powershell = Join-Path $PSHOME 'powershell.exe'
    if (-not (Test-Path -LiteralPath $powershell)) { $powershell = Join-Path $PSHOME 'pwsh.exe' }
    $script:runs++
    $record = [ordered]@{name=($Leaf+'-'+$script:runs);executable=$powershell;arguments=$args}
    $result = Invoke-AnnotationOwnedProcess -Record $record -WorkingDirectory $root -Environment $environment -LogDirectory $parent -TimeoutMilliseconds 30000
    if (-not $result.cleanup_complete -or $result.reason -notin @('completed','nonzero_exit')) { throw "Acceptance contract child lifecycle failed: $($result | ConvertTo-Json -Compress)" }
    $text = [IO.File]::ReadAllText((Join-Path $parent $result.stdout)) + [IO.File]::ReadAllText((Join-Path $parent $result.stderr))
    $report = Join-Path $destination 'report.json'
    return @{ Code=$result.exit_code; Text=$text; Report=$(if (Test-Path $report) { Get-Content $report -Raw | ConvertFrom-Json } else { $null }); Directory=$destination }
}
# A plan-only or regression-only result must never masquerade as milestone acceptance.
$plan = Run 'plan' @('-PlanOnly')
Check ($plan.Code -eq 3 -and $null -ne $plan.Report -and -not $plan.Report.milestone_accepted) 'plan writes a machine report and exits acceptance-gap (3), not green'
Check (@($plan.Report.scenarios).Count -eq 7 -and @($plan.Report.scenarios | Where-Object { $_.status -ne 'BLOCKED' }).Count -eq 0) 'all seven unexecuted scenarios remain explicitly BLOCKED'
Check ($plan.Report.regression.status -eq 'NOT_RUN' -and $plan.Report.model_invoked -eq $false -and (Test-Path (Join-Path $plan.Directory 'temp'))) 'plan declares unrun regression, no model invocation and owned temp'
$partial = Run 'partial' @('-Scope','Regression','-PlanOnly')
Check ($partial.Code -eq 3 -and -not $partial.Report.milestone_accepted) 'Regression scope cannot turn unrun checks into exit zero'
$before = (Get-FileHash (Join-Path $plan.Directory 'report.json')).Hash
$repeat = Run 'plan' @('-PlanOnly')
Check ($repeat.Code -ne 0 -and (Get-FileHash (Join-Path $plan.Directory 'report.json')).Hash -eq $before) 'existing evidence directory refuses without overwriting report'
$bad = Run 'bad-python' @('-Scope','Regression','-PythonPath',(Join-Path $parent 'absent-python.exe'))
Check ($bad.Code -eq 1 -and $bad.Report.regression.status -eq 'FAIL' -and -not $bad.Report.milestone_accepted -and $bad.Report.error -match 'PythonPath') 'missing explicit interpreter is reported FAIL before running suites'
Check ($plan.Report.exit_code -eq 3 -and $bad.Report.exit_code -eq 1) 'machine report carries the exact process exit contract for blocked and failed runs'
foreach ($path in @('D:Users/python.exe','/Users/python.exe','\Users\python.exe','\\?\D:\python.exe')) {
    $refused = Run ('ambiguous-'+$checks) @('-PythonPath',$path)
    Check ($refused.Code -eq 1 -and $refused.Report.error -match 'fully qualified' -and $refused.Report.regression.checks.Count -eq 0) 'ambiguous PythonPath refuses before any suite starts'
}
Write-Host "$checks acceptance contract checks passed. Evidence retained in ignored runtime."
