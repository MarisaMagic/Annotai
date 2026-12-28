$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$wrapper = Join-Path $root 'scripts\annotation.ps1'
Import-Module (Join-Path $root 'scripts\Annotai.psm1') -Force
$environment = New-AnnotaiEnvironment -Root $root
$powershell = Join-Path $root '.tools\powershell\pwsh.exe'
function Invoke-Wrapper([string[]]$Arguments) {
    $info = New-AnnotaiProcessInfo -FilePath $powershell -Arguments (@('-NoProfile','-File',$wrapper) + $Arguments) -WorkingDirectory $environment.TEMP -Environment $environment
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $process = [Diagnostics.Process]::Start($info)
    $stdout = $process.StandardOutput.ReadToEndAsync()
    $stderr = $process.StandardError.ReadToEndAsync()
    try {
        if (-not $process.WaitForExit(600000)) {
            $process.Kill($true)
            if (-not $process.WaitForExit(10000)) { throw 'Timed-out wrapper could not be reaped.' }
            throw 'Wrapper test exceeded 10-minute deadline; child tree killed and reaped.'
        }
        if (-not $stdout.Wait(10000) -or -not $stderr.Wait(10000)) { throw 'Wrapper test output did not close within 10 seconds.' }
        return @{ Code = $process.ExitCode; Out = $stdout.Result; Err = $stderr.Result }
    } finally { $process.Dispose() }
}
# Break caught: reporting missing GUI tests as a green test run.
$gui = Invoke-Wrapper @('-Action','TestGui')
if ($gui.Code -ne 0 -or $gui.Out -notmatch 'GUI interaction:' -or $gui.Out -notmatch 'GUI bridge:' -or $gui.Out -notmatch 'GUI recovery: 60/60 checks passed' -or $gui.Out -notmatch 'GUI tools: \d+ checks passed, 0 failed' -or $gui.Out -notmatch 'Workbench:' -or $gui.Out -notmatch 'Navigation:' -or $gui.Out -notmatch 'Follow:' -or $gui.Out -notmatch 'Localization:' -or $gui.Out -notmatch 'Project entry:' -or $gui.Out -match 'Example:') { throw "FAIL: TestGui must execute portable production GUI checks including project entry, without requiring ignored local example assets (exit $($gui.Code)): $($gui.Out)$($gui.Err)" }
Write-Host 'PASS: TestGui executes current production GUI modules, not zero tests'
# Break caught: ambient cwd or target-dir selecting a different core binary.
$build = Invoke-Wrapper @('-Action','Build')
$binary = Join-Path $root '.runtime\annotation-core\target\debug\annotai-core.exe'
if ($build.Code -ne 0 -or $build.Out -notlike "*$binary*" -or -not (Test-Path -LiteralPath $binary)) { throw "FAIL: private build failed: $($build.Out)$($build.Err)" }
Write-Host 'PASS: Build from unrelated cwd reports the fixed private binary'
# Break caught: Test action not forwarding the focused integration-test target.
$tests = Invoke-Wrapper @('-Action','Test','-TestName','protocol')
if ($tests.Code -ne 0 -or $tests.Out -notmatch 'test result: ok' -or $tests.Out -notmatch 'binary_enforces_exact_one_mib') { throw "FAIL: focused Test action failed: $($tests.Out)$($tests.Err)" }
Write-Host 'PASS: Test executes the real protocol integration tests'
# Break caught: storage/image behavior works in-process but not through the fixed executable.
$projects = Invoke-Wrapper @('-Action','Test','-TestName','project')
if ($projects.Code -ne 0 -or $projects.Out -notmatch 'test result: ok' -or $projects.Out -notmatch 'executable_persists_across_real_children') { throw "FAIL: project Test action failed: $($projects.Out)$($projects.Err)" }
Write-Host 'PASS: Test executes real project/image integration tests and persisted executable calls'
