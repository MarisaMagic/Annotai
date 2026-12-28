# Test/acceptance execution layer only; no replaceable public suite list.
if (-not ('AnnotationOwnedProcess' -as [type])) {
    Add-Type -Path (Join-Path $PSScriptRoot 'owned-process.cs')
}
function Resolve-AnnotationExecutablePath([string]$Path) {
    # Deliberately support ordinary drive-absolute and UNC paths only, not device
    # namespaces, drive-relative or current-drive-rooted paths. Validate before IO.
    if (-not $Path -or $Path -match '^[\\/]{2}[?.]' -or
        ($Path -notmatch '^[A-Za-z]:[\\/]' -and $Path -notmatch '^\\\\[^\\/]+\\[^\\/]+\\[^\\/]+')) {
        throw 'PythonPath/executable must be fully qualified (drive-absolute or UNC), not drive-relative, current-drive-rooted or device syntax.'
    }
    $full = [IO.Path]::GetFullPath($Path)
    if (-not (Test-Path -LiteralPath $full -PathType Leaf)) { throw 'PythonPath/executable does not name an existing authorized file; no PATH fallback.' }
    return $full
}
function Get-AnnotationAcceptanceOutcome([string]$Scope, [object[]]$Checks) {
    if (-not $Checks.Count -or @($Checks | Where-Object { $_.status -ne 'PASS' }).Count) {
        return @{ status='FAIL'; exit_code=1; milestone_accepted=$false }
    }
    if ($Scope -eq 'Regression') { return @{ status='REGRESSION_PASS_ONLY'; exit_code=0; milestone_accepted=$false } }
    return @{ status='ACCEPTANCE_BLOCKED'; exit_code=3; milestone_accepted=$false }
}
function Invoke-AnnotationOwnedProcess {
    param([System.Collections.IDictionary]$Record, [string]$WorkingDirectory,
        [System.Collections.IDictionary]$Environment, [string]$LogDirectory,
        [int]$TimeoutMilliseconds=600000, [int]$DrainMilliseconds=2000,
        [int]$CleanupMilliseconds=10000, [scriptblock]$Persist)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $Record.status='RUNNING'; $Record.reason='starting'; $Record.exit_code=$null
    $Record.pid=$null; $Record.process_started_utc=$null; $Record.birth_filetime=$null
    $Record.started_utc=[DateTime]::UtcNow.ToString('o')
    $Record.stdout=$Record.name+'.stdout.txt'; $Record.stderr=$Record.name+'.stderr.txt'
    $Record.logs_closed=$false; $Record.logs_partial=$true; $Record.cleanup_complete=$false
    $Record.duration_seconds=0; $Record.error=$null; $Record.cleanup_error=$null
    $Record.timeout_milliseconds=$TimeoutMilliseconds; $Record.drain_milliseconds=$DrainMilliseconds; $Record.cleanup_milliseconds=$CleanupMilliseconds
    if ($Persist) { & $Persist }
    try {
        $info = New-AnnotaiProcessInfo -FilePath $Record.executable -Arguments $Record.arguments -WorkingDirectory $WorkingDirectory -Environment $Environment
        $created = [Action[int,long]] {
            param($childId,$birth)
            $Record.pid=$childId; $Record.birth_filetime=$birth
            $Record.process_started_utc=[DateTime]::FromFileTimeUtc($birth).ToString('o')
            $Record.reason='created_suspended'
            if ($Persist) { & $Persist }
        }
        $r = [AnnotationOwnedProcess]::Run($info.FileName,$info.Arguments,$info.WorkingDirectory,$Environment,
            (Join-Path $LogDirectory $Record.stdout),(Join-Path $LogDirectory $Record.stderr),
            $TimeoutMilliseconds,$DrainMilliseconds,$CleanupMilliseconds,$created)
        $Record.exit_code=$r.ExitCode; $Record.pid=$r.Pid; $Record.birth_filetime=$r.BirthFileTime
        $Record.reason=$r.Reason; $Record.error=$r.Error; $Record.cleanup_error=$r.CleanupError
        $Record.native_error_code=$r.NativeErrorCode; $Record.error_operation=$r.ErrorOperation; $Record.exception_type=$r.ExceptionType
        $Record.contained=$r.Assigned; $Record.resumed=$r.Resumed
        $Record.cleanup_complete=$r.CleanupComplete; $Record.logs_closed=$r.LogsClosed; $Record.logs_partial=$r.LogsPartial
        $Record.active_processes_after_cleanup=$r.ActiveAfterCleanup
        $Record.status=if($r.Reason -eq 'completed' -and $r.CleanupComplete -and -not $r.Error){'PASS'}else{'FAIL'}
    } catch {
        $Record.status='FAIL'; $Record.reason='execution_error'; $Record.error=$_.Exception.Message
    } finally {
        $Record.duration_seconds=$clock.Elapsed.TotalSeconds
        if ($Persist) { & $Persist }
    }
    return $Record
}
