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
    $process.WaitForExit()
    return @{ Code = $process.ExitCode; Out = $stdout.Result; Err = $stderr.Result }
}
# Break caught: reporting missing GUI tests as a green test run.
$gui = Invoke-Wrapper @('-Action','TestGui')
if ($gui.Code -ne 2 -or "$($gui.Out)$($gui.Err)" -notmatch 'not available') { throw "FAIL: TestGui must explicitly report unavailable (exit $($gui.Code)): $($gui.Out)$($gui.Err)" }
Write-Host 'PASS: TestGui is explicitly unavailable, not silently green'
# Break caught: ambient cwd or target-dir selecting a different core binary.
$build = Invoke-Wrapper @('-Action','Build')
$binary = Join-Path $root '.runtime\annotation-core\target\debug\annotai-core.exe'
if ($build.Code -ne 0 -or $build.Out -notlike "*$binary*" -or -not (Test-Path -LiteralPath $binary)) { throw "FAIL: private build failed: $($build.Out)$($build.Err)" }
Write-Host 'PASS: Build from unrelated cwd reports the fixed private binary'
# Break caught: Test action not forwarding the focused integration-test target.
$tests = Invoke-Wrapper @('-Action','Test','-TestName','protocol')
if ($tests.Code -ne 0 -or $tests.Out -notmatch 'test result: ok' -or $tests.Out -notmatch 'binary_enforces_exact_one_mib') { throw "FAIL: focused Test action failed: $($tests.Out)$($tests.Err)" }
Write-Host 'PASS: Test executes the real protocol integration tests'
