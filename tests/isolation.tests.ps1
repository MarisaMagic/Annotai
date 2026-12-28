$ErrorActionPreference = 'Stop'
$module = Join-Path (Split-Path $PSScriptRoot -Parent) 'scripts\Annotai.psm1'
if (-not (Test-Path -LiteralPath $module)) { throw 'FAIL: isolation module is not implemented.' }
Import-Module $module -Force
$root = Join-Path ([IO.Path]::GetTempPath()) ('annotai-test-' + [guid]::NewGuid().ToString('N'))
$failures = 0
$checks = 0
function Check([bool]$Condition, [string]$Message) {
    $script:checks++
    if (-not $Condition) { $script:failures++; Write-Host "FAIL: $Message" -ForegroundColor Red }
    else { Write-Host "PASS: $Message" }
}
try {
    # Break caught: forwarding ambient credentials or the current OpenCode session.
    $ambient = @{ PATH = $env:PATH; SystemRoot = $env:SystemRoot; ANTHROPIC_API_KEY = 'must-not-leak'; OPENCODE_SESSION_ID = 'official-session'; OPENCODE_CONFIG_CONTENT = '{"plugins":["untrusted"]}'; XDG_STATE_HOME = 'C:\official-state'; HTTPS_PROXY = 'http://private:secret@127.0.0.1:7890'; HTTP_PROXY = 'http://127.0.0.1:7890' }
    $private = New-AnnotaiEnvironment -Root $root -Inherited $ambient
    Check (-not $private.ContainsKey('ANTHROPIC_API_KEY')) 'provider credentials are not inherited'
    Check (-not $private.ContainsKey('OPENCODE_SESSION_ID')) 'official session identity is not inherited'
    Check (-not $private.ContainsKey('OPENCODE_CONFIG_CONTENT')) 'ambient inline configuration is not inherited'
    Check (-not $private.ContainsKey('HTTPS_PROXY')) 'authenticated proxy credentials are not inherited'
    Check ($private.HTTP_PROXY -eq 'http://127.0.0.1:7890') 'non-authenticated proxy can still provide network access'
    Check ($private.XDG_STATE_HOME.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) 'service state is inside private root'
    Check ($private.OPENCODE_DB.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) 'database is inside private root'
    Check ($private.RUNE_DIRS_ROOT.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) 'desktop profile is inside private root'
    Check ($private['RUNE_CREDENTIALS'] -eq 'memory') 'desktop plugin secrets cannot access the shared Windows credential store'
    Check ($private.USERPROFILE.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) 'automatic home-based discovery uses a private home'
    Check ($private.TEMP.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) 'temporary files are private'
    Check ($ambient.XDG_STATE_HOME -eq 'C:\official-state') 'building child environment does not mutate caller'
    $windowsCase = New-AnnotaiEnvironment -Root $root -Inherited @{ Path = 'C:\Windows\System32'; SystemRoot = $env:SystemRoot }
    Check ($windowsCase.PATH.EndsWith('C:\Windows\System32')) 'Windows mixed-case Path is preserved'

    # Break caught: failing to materialize a usable clean profile or overwriting user edits.
    Initialize-AnnotaiRuntime -Root $root
    $config = Join-Path $root '.runtime\config\opencode\opencode.json'
    Check (Test-Path -LiteralPath $config) 'clean configuration is created'
    # Break caught: the Windows folder picker resolves %USERPROFILE%\Desktop
    # inside the isolated home, then reports Location unavailable if it is absent.
    $privateDesktop = Join-Path $private.USERPROFILE 'Desktop'
    Check (Test-Path -LiteralPath $privateDesktop -PathType Container) 'isolated home contains a usable Desktop for native folder pickers'
    if (Test-Path -LiteralPath $privateDesktop -PathType Container) {
        [IO.File]::WriteAllText((Join-Path $privateDesktop 'keep.txt'), 'private user file')
    }
    $settings = Get-Content -LiteralPath $config -Raw | ConvertFrom-Json
    Check ($settings.update -eq 'disable') 'private CLI updates are disabled'
    [IO.File]::WriteAllText($config, '{"update":"disable","username":"my-annotai"}')
    Initialize-AnnotaiRuntime -Root $root
    Check ((Get-Content -LiteralPath $config -Raw | ConvertFrom-Json).username -eq 'my-annotai') 'initialization preserves private user settings'
    Check ((Test-Path -LiteralPath (Join-Path $privateDesktop 'keep.txt')) -and [IO.File]::ReadAllText((Join-Path $privateDesktop 'keep.txt')) -eq 'private user file') 'reinitialization preserves existing isolated Desktop files'

    # Break caught: fallback to official CLI, wrong backend port, or missing explicit server.
    $missingRejected = $false
    try { Get-AnnotaiCli -Root $root | Out-Null } catch { $missingRejected = $true }
    Check $missingRejected 'missing private CLI fails instead of consulting PATH'
    $command = Get-AnnotaiDesktopArguments -Server 'http://127.0.0.1:28994'
    Check ($command -contains '--server' -and $command -contains 'http://127.0.0.1:28994') 'desktop explicitly targets only the private server'
    $badTargetRejected = $false
    try { Get-AnnotaiDesktopArguments -Server 'http://127.0.0.1:28894' | Out-Null } catch { $badTargetRejected = $true }
    Check $badTargetRejected 'official default service port is rejected'
    $remoteRejected = $false
    try { Get-AnnotaiDesktopArguments -Server 'http://example.com:28994' | Out-Null } catch { $remoteRejected = $true }
    Check $remoteRejected 'non-loopback backend is rejected'

    # Break caught: claiming environment isolation but passing the parent environment on spawn.
    $powershell = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
    $probe = '$ProgressPreference="SilentlyContinue";$e=@{};Get-ChildItem Env:|ForEach-Object{$e[$_.Name]=$_.Value};$e|ConvertTo-Json -Compress'
    $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($probe))
    $start = New-AnnotaiProcessInfo -FilePath $powershell -Arguments @('-NoProfile', '-EncodedCommand', $encoded) -WorkingDirectory $root -Environment $private
    $start.RedirectStandardOutput = $true
    $process = [Diagnostics.Process]::Start($start)
    $actual = $process.StandardOutput.ReadToEnd() | ConvertFrom-Json
    $process.WaitForExit()
    Check ($process.ExitCode -eq 0 -and $actual.XDG_STATE_HOME -eq $private.XDG_STATE_HOME) 'real child receives private service state'
    Check (-not $actual.ANTHROPIC_API_KEY -and -not $actual.OPENCODE_SESSION_ID) 'real child does not receive ambient credentials or session'
    Check ($actual.USERPROFILE -eq $private.USERPROFILE) 'real child receives private home'

    # Break caught: incorrect Windows command-line escaping changes user paths or quoted values.
    $probeFile = Join-Path $root 'argument probe.ps1'
    [IO.File]::WriteAllText($probeFile, '@{values=@($args | ForEach-Object { [string]$_ })} | ConvertTo-Json -Compress')
    $quoted = New-AnnotaiProcessInfo -FilePath $powershell -Arguments @('-NoProfile','-File',$probeFile,'a folder with spaces\','embedded"quote','') -WorkingDirectory $root -Environment $private
    $quoted.RedirectStandardOutput = $true
    $argumentProcess = [Diagnostics.Process]::Start($quoted)
    $received = @((($argumentProcess.StandardOutput.ReadToEnd()) | ConvertFrom-Json).values)
    $argumentProcess.WaitForExit()
    Check ($received.Count -eq 3 -and $received[0] -eq 'a folder with spaces\' -and $received[1] -eq 'embedded"quote' -and $received[2] -eq '') 'process arguments preserve spaces, quotes and empty strings'

    # Break caught: stopping an arbitrary PID from a stale or edited state file.
    $unrelated = Start-Process -FilePath $powershell -ArgumentList @('-NoProfile','-Command','Start-Sleep -Seconds 20') -WindowStyle Hidden -PassThru
    try {
        [IO.File]::WriteAllText((Join-Path $root '.runtime\bin\opencode.exe'), 'not executable')
        $fakeState = @{ pid = $unrelated.Id; started = $unrelated.StartTime.ToUniversalTime().Ticks.ToString(); server = 'http://127.0.0.1:28994' }
        $fakeState | ConvertTo-Json | Set-Content (Join-Path $root '.runtime\state\launcher.json')
        $stopRejected = $false
        try { Stop-AnnotaiServer -Root $root } catch { $stopRejected = $true }
        $unrelated.Refresh()
        Check ($stopRejected -and -not $unrelated.HasExited) 'stop refuses a live PID with the wrong executable'
    } finally { if (-not $unrelated.HasExited) { $unrelated.Kill(); $unrelated.WaitForExit() } }

    $testPort = Get-Random -Minimum 20000 -Maximum 28000
    $heldPort = New-Object Net.Sockets.TcpListener([Net.IPAddress]::Loopback,$testPort)
    try {
        $heldPort.Start()
        Remove-Item -LiteralPath (Join-Path $root '.runtime\state\launcher.json')
        $collisionRejected = $false
        try { Start-AnnotaiServer -Root $root -Port $testPort | Out-Null } catch { $collisionRejected = $_.Exception.Message -like '*unavailable*' }
        Check $collisionRejected 'occupied port fails before a private process can start or attach'
    } finally { $heldPort.Stop() }

    # Break caught: checking only the executable path, not the birth time of a reused PID.
    $ownedTestExe = Join-Path $root '.runtime\bin\opencode.exe'
    Copy-Item -LiteralPath (Join-Path $env:SystemRoot 'System32\cmd.exe') -Destination $ownedTestExe -Force
    $samePath = Start-Process -FilePath $ownedTestExe -ArgumentList @('/d','/c','ping -n 20 127.0.0.1 > nul') -WindowStyle Hidden -PassThru
    try {
        $stale = [pscustomobject]@{ pid = $samePath.Id; started = '0'; server = 'http://127.0.0.1:28994' }
        Check (-not (Test-AnnotaiOwnedProcess -Root $root -State $stale)) 'same executable with different process start time is not owned'
    } finally { if (-not $samePath.HasExited) { $samePath.Kill(); $samePath.WaitForExit() } }
} finally {
    if (Test-Path -LiteralPath $root) { Remove-Item -LiteralPath $root -Recurse -Force }
}
if ($failures) { throw "$failures of $checks isolation checks failed." }
Write-Host "$checks isolation checks passed."
