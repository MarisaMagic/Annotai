$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
Import-Module (Join-Path $root 'scripts/Annotai.psm1') -Force
$owned = Join-Path $root ('.runtime/verification/annotation/owned-process-tests-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $owned -Force | Out-Null
$exe = Join-Path $owned 'fixture.exe'
# Compile an independent real console executable with the inbox Framework compiler.
$compiler = Join-Path $env:SystemRoot 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
& $compiler /nologo /target:exe "/out:$exe" (Join-Path $PSScriptRoot 'fixtures/owned-process.cs')
if ($LASTEXITCODE) { throw 'Fixture build failed.' }
$helper = Join-Path $PSScriptRoot 'owned-process.ps1'
if (-not (Test-Path $helper)) { throw 'FAIL: owned execution helper does not exist; no bounded containment contract.' }
. $helper
$environment = New-AnnotaiEnvironment -Root $owned
New-Item -ItemType Directory -Force -Path $environment.TEMP | Out-Null
$checks = 0
function Check([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw "FAIL: $Message" }
    $script:checks++; Write-Host "PASS: $Message"
}
function Run([string]$Mode, [int]$Timeout = 5000, [string]$File = $exe) {
    $marker = Join-Path $owned "$Mode.marker"
    $record = [ordered]@{ name=$Mode; executable=$File; arguments=@($Mode,$marker) }
    $result = Invoke-AnnotationOwnedProcess -Record $record -WorkingDirectory $owned -Environment $environment -LogDirectory $owned -TimeoutMilliseconds $Timeout -DrainMilliseconds 200 -CleanupMilliseconds 3000 -Persist {
        [IO.File]::AppendAllText((Join-Path $owned "$Mode.snapshots.jsonl"),($record | ConvertTo-Json -Compress -Depth 6)+[Environment]::NewLine)
    }
    $record | ConvertTo-Json -Depth 8 | Set-Content (Join-Path $owned "$Mode.result.json")
    return $result
}
$ok = Run 'success'
Check ($ok.status -eq 'PASS' -and $ok.exit_code -eq 0 -and $ok.pid -gt 0 -and $ok.process_started_utc -and $ok.cleanup_complete -and $ok.logs_closed) 'real success records PID/birth/closed logs and zero active owned processes'
Check ((Get-Content (Join-Path $owned $ok.stdout) -Raw) -match 'fixture-start:success' -and (Get-Content (Join-Path $owned $ok.stderr) -Raw) -match 'fixture-stderr') 'stdout and stderr are actual fixture output'
$snapshots = @(Get-Content (Join-Path $owned 'success.snapshots.jsonl') | ForEach-Object { $_ | ConvertFrom-Json })
Check ($snapshots.Count -eq 3 -and $snapshots[0].status -eq 'RUNNING' -and $null -eq $snapshots[0].pid -and $snapshots[1].reason -eq 'created_suspended' -and $snapshots[1].pid -eq $ok.pid -and $snapshots[1].birth_filetime -eq $ok.birth_filetime -and $snapshots[2].cleanup_complete) 'record persists before start, suspended PID/birth before resume, and final cleanup'
$failed = Run 'nonzero'
Check ($failed.status -eq 'FAIL' -and $failed.exit_code -eq 17 -and $failed.reason -eq 'nonzero_exit' -and $failed.cleanup_complete) 'nonzero child exit remains FAIL with its actual code'
$start = Run 'start-failure' 1000 (Join-Path $owned 'missing.exe')
Check ($start.native_error_code -eq 2 -and $start.error_operation -eq 'CreateProcessW' -and $start.exception_type -eq 'System.ComponentModel.Win32Exception') 'real missing executable retains native error code operation and exception type'
Check ($start.status -eq 'FAIL' -and $start.reason -eq 'start_failure' -and $null -eq $start.pid -and $null -eq $start.exit_code -and $start.error -and (Test-Path (Join-Path $owned $start.stdout))) 'failed CreateProcess still has command, failure and partial log record'
$outsiderInfo = New-AnnotaiProcessInfo -FilePath $exe -Arguments @('child',(Join-Path $owned 'outside.marker')) -WorkingDirectory $owned -Environment $environment
$outsider = [Diagnostics.Process]::Start($outsiderInfo)
$timedOut = @()
try {
$throwRecord=[ordered]@{name='callback-throw';executable=$exe;arguments=@('success',(Join-Path $owned 'callback.marker'))}
$throwResult=Invoke-AnnotationOwnedProcess -Record $throwRecord -WorkingDirectory $owned -Environment $environment -LogDirectory $owned -TimeoutMilliseconds 1000 -CleanupMilliseconds 3000 -Persist {
    if($throwRecord.reason -eq 'created_suspended'){throw 'owned persistence callback failed'}
}
Check ($throwResult.status -eq 'FAIL' -and $throwResult.pid -gt 0 -and -not $throwResult.resumed -and $throwResult.cleanup_complete -and $throwResult.active_processes_after_cleanup -eq 0) 'created callback failure never resumes and reaps retained suspended child'
$callbackChild=Get-Process -Id $throwResult.pid -ErrorAction SilentlyContinue
Check (-not $callbackChild -or $callbackChild.StartTime.ToUniversalTime().ToFileTimeUtc() -ne $throwResult.birth_filetime) 'actual suspended callback-failure process identity is no longer running'
Check ((Get-Item (Join-Path $owned $throwResult.stdout)).Length -eq 0 -and -not $outsider.HasExited) 'callback failure executes no child code and leaves independent sibling alive'
foreach ($mode in @('parent-timeout','parent-exit')) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $r = Run $mode 2000
    $timedOut += $r
    Check ($clock.ElapsedMilliseconds -lt 9000 -and $r.status -eq 'FAIL' -and $r.cleanup_complete -and $r.logs_closed -and $r.active_processes_after_cleanup -eq 0) "$mode returns bounded and reaps the entire owned job"
    Check ($r.reason -eq $(if($mode -eq 'parent-timeout'){'run_timeout'}else{'descendant_drain_timeout'})) "$mode keeps run vs descendant-drain failure distinct"
    $marker = (Get-Content (Join-Path $owned "$mode.marker") -Raw).Split('|')
    $child = Get-Process -Id ([int]$marker[0]) -ErrorAction SilentlyContinue
    Check (-not $child -or $child.StartTime.ToUniversalTime().Ticks -ne [long]$marker[1]) "$mode actual marked descendant no longer running"
    Check ((Get-Content (Join-Path $owned $r.stdout) -Raw) -match 'child-inherited-output' -and $r.logs_partial) "$mode preserves inherited output and marks logs partial"
}
Check (-not $outsider.HasExited) 'cleanup never terminates an independent same-executable sibling outside its job'
} finally {
    # Only the retained handle we created, never name/user/PID-tree discovery.
    if (-not $outsider.HasExited) { $outsider.Kill(); if(-not $outsider.WaitForExit(3000)){throw 'Owned independent fixture did not reap.'} }
    $outsider.Dispose()
}
$blocked = Get-AnnotationAcceptanceOutcome -Scope Milestone -Checks @($ok)
$regression = Get-AnnotationAcceptanceOutcome -Scope Regression -Checks @($ok)
Check ($blocked.exit_code -eq 3 -and $blocked.status -eq 'ACCEPTANCE_BLOCKED' -and -not $blocked.milestone_accepted) 'real successful execution still blocks default milestone'
Check ($regression.exit_code -eq 0 -and $regression.status -eq 'REGRESSION_PASS_ONLY' -and -not $regression.milestone_accepted) 'explicit regression success is conditional only'
foreach ($r in (@($failed,$start)+$timedOut)) {
    Check ((Get-AnnotationAcceptanceOutcome -Scope Regression -Checks @($ok,$r)).exit_code -eq 1) 'execution failure cannot be hidden by another successful suite'
}
foreach ($bad in @('D:Users/python.exe','/Users/python.exe','\Users\python.exe','\\?\D:\python.exe','python.exe',$exe.Substring(2),($exe.Substring(0,2)+$exe.Substring(3)))) {
    $refused = $false
    try { Resolve-AnnotationExecutablePath $bad | Out-Null } catch { $refused = $true }
    Check $refused "ambiguous executable path refused: $bad"
}
Check ((Resolve-AnnotationExecutablePath $exe) -eq [IO.Path]::GetFullPath($exe)) 'fully qualified existing path normalized exactly'
Write-Host "$checks owned execution checks passed. Evidence: $owned"
