Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function New-AnnotaiEnvironment {
    param([Parameter(Mandatory)][string]$Root, [System.Collections.IDictionary]$Inherited = [Environment]::GetEnvironmentVariables())
    $Root = [IO.Path]::GetFullPath($Root)
    $runtime = Join-Path $Root '.runtime'
    $privateHome = Join-Path $runtime 'home'
    $source = @{}
    foreach ($key in $Inherited.Keys) { $source[[string]$key] = $Inherited[$key] }
    $result = @{}
    # Allowlist, rather than a list of known API keys: new providers must not leak in.
    foreach ($name in @('SystemRoot','WINDIR','SystemDrive','COMSPEC','PATHEXT','PATH','PROCESSOR_ARCHITECTURE','PROCESSOR_IDENTIFIER','NUMBER_OF_PROCESSORS','OS','LANG','LC_ALL','HTTP_PROXY','HTTPS_PROXY','ALL_PROXY','NO_PROXY')) {
        if ($source.ContainsKey($name)) { $result[$name] = [string]$source[$name] }
    }
    foreach ($proxy in @('HTTP_PROXY','HTTPS_PROXY','ALL_PROXY')) {
        if ($result.ContainsKey($proxy)) {
            $uri = $null
            if (-not [Uri]::TryCreate($result[$proxy],[UriKind]::Absolute,[ref]$uri) -or $uri.UserInfo -or $uri.Query -or $uri.Fragment) { $result.Remove($proxy) }
        }
    }
    $result.USERPROFILE = $privateHome
    $result.HOME = $privateHome
    $result.HOMEDRIVE = [IO.Path]::GetPathRoot($privateHome).TrimEnd('\')
    $result.HOMEPATH = $privateHome.Substring($result.HOMEDRIVE.Length)
    $result.APPDATA = Join-Path $privateHome 'AppData\Roaming'
    $result.LOCALAPPDATA = Join-Path $privateHome 'AppData\Local'
    $result.XDG_CONFIG_HOME = Join-Path $runtime 'config'
    $result.XDG_DATA_HOME = Join-Path $runtime 'data'
    $result.XDG_STATE_HOME = Join-Path $runtime 'state'
    $result.XDG_CACHE_HOME = Join-Path $runtime 'cache'
    $result.OPENCODE_CONFIG_DIR = Join-Path $result.XDG_CONFIG_HOME 'opencode'
    $result.OPENCODE_DB = Join-Path $result.XDG_DATA_HOME 'opencode\annotai.db'
    $result.RUNE_DIRS_ROOT = Join-Path $runtime 'desktop'
    # Rune's OS keyring uses fixed per-plugin names, independent of its data directory.
    $result.RUNE_CREDENTIALS = 'memory'
    $result.TEMP = Join-Path $runtime 'temp'
    $result.TMP = $result.TEMP
    $result.CARGO_HOME = Join-Path $Root '.tools\cargo'
    $result.RUSTUP_HOME = Join-Path $Root '.tools\rustup'
    $result.BUN_INSTALL_CACHE_DIR = Join-Path $runtime 'cache\bun'
    $privateBin = Join-Path $runtime 'bin'
    $result.PATH = (@($privateBin, (Join-Path $Root '.tools\powershell'), (Join-Path $Root '.tools\bun\bun-windows-x64'), (Join-Path $result.CARGO_HOME 'bin'), $result['PATH']) -join ';')
    $result.NO_PROXY = '127.0.0.1,localhost,::1'
    return $result
}

function Initialize-AnnotaiRuntime {
    param([Parameter(Mandatory)][string]$Root)
    $environment = New-AnnotaiEnvironment -Root $Root
    foreach ($key in @('USERPROFILE','APPDATA','LOCALAPPDATA','XDG_CONFIG_HOME','XDG_DATA_HOME','XDG_STATE_HOME','XDG_CACHE_HOME','OPENCODE_CONFIG_DIR','RUNE_DIRS_ROOT','TEMP')) {
        New-Item -ItemType Directory -Force -Path $environment[$key] | Out-Null
    }
    # Native Windows pickers resolve the Desktop through the isolated USERPROFILE.
    # Materialize it without redirecting or copying the user's real Desktop.
    New-Item -ItemType Directory -Force -Path (Join-Path $environment.USERPROFILE 'Desktop') | Out-Null
    foreach ($path in @('.runtime\data\opencode','.runtime\logs','.runtime\bin','.runtime\workspaces','.runtime\verification')) {
        New-Item -ItemType Directory -Force -Path (Join-Path $Root $path) | Out-Null
    }
    $config = Join-Path $environment.OPENCODE_CONFIG_DIR 'opencode.json'
    if (-not (Test-Path -LiteralPath $config)) {
        [IO.File]::WriteAllText($config, '{"$schema":"https://opencode.ai/config.json","update":"disable"}' + [Environment]::NewLine)
    }
}

function Get-AnnotaiCli {
    param([Parameter(Mandatory)][string]$Root)
    $cli = Join-Path $Root '.runtime\bin\opencode.exe'
    if (-not (Test-Path -LiteralPath $cli -PathType Leaf)) { throw 'Private CLI is missing. Run scripts/install-local-tools.ps1. Official PATH fallback is prohibited.' }
    return [IO.Path]::GetFullPath($cli)
}

function Get-AnnotaiDesktopArguments {
    param([Parameter(Mandatory)][string]$Server, [string]$Root, [switch]$Annotation)
    $uri = $null
    if (-not [Uri]::TryCreate($Server, [UriKind]::Absolute, [ref]$uri) -or $uri.Scheme -ne 'http' -or $uri.Host -ne '127.0.0.1' -or $uri.Port -in @(80,4096,28894,49374) -or $uri.AbsolutePath -ne '/' -or $uri.UserInfo -or $uri.Query -or $uri.Fragment) {
        throw 'Annotai requires an explicit private http://127.0.0.1:<port> endpoint, not an official/default service port.'
    }
    $arguments = @('--live','--server',$Server,'--no-local-server')
    if ($Annotation) {
        if (-not $Root) { throw 'Annotation plugin root is missing.' }
        $plugin = [IO.Path]::GetFullPath((Join-Path $Root 'annotation\gui'))
        foreach ($file in @('plugin.toml','init.js','panel.js','viewport.js','canvas.js','interaction.js','gallery.js','categories.js','bridge.js','agent_bridge.js','tools.js','notifications.js','project_state.js','actions.js','locales/en.json','locales/zh-CN.json')) {
            if (-not (Test-Path -LiteralPath (Join-Path $plugin $file) -PathType Leaf)) { throw "Annotation plugin is missing $file at $plugin." }
        }
        $core = [IO.Path]::GetFullPath((Join-Path $Root '.runtime\annotation-core\target\debug\annotai-core.exe'))
        if (-not (Test-Path -LiteralPath $core -PathType Leaf)) { throw 'Annotation core is missing. Build the controlled private binary with scripts/annotation.ps1 -Action Build.' }
        $arguments += @('--plugin-dir', $plugin, '--annotai-core', $core)
    }
    return $arguments
}

function ConvertTo-AnnotaiCommandLine {
    param([string[]]$Arguments)
    return (($Arguments | ForEach-Object {
        if ($_ -notmatch '[\s"]' -and $_.Length -gt 0) { $_ }
        else { '"' + ([regex]::Replace([regex]::Replace($_, '(\\*)"', '$1$1\"'), '(\\+)$', '$1$1')) + '"' }
    }) -join ' ')
}

function New-AnnotaiProcessInfo {
    param([Parameter(Mandatory)][string]$FilePath, [string[]]$Arguments = @(), [Parameter(Mandatory)][string]$WorkingDirectory, [Parameter(Mandatory)][hashtable]$Environment)
    if (-not [IO.Path]::IsPathRooted($FilePath)) { throw 'An absolute executable path is required.' }
    $info = New-Object Diagnostics.ProcessStartInfo
    $info.FileName = $FilePath
    $info.Arguments = ConvertTo-AnnotaiCommandLine -Arguments $Arguments
    $info.WorkingDirectory = $WorkingDirectory
    $info.UseShellExecute = $false
    $info.EnvironmentVariables.Clear()
    foreach ($item in $Environment.GetEnumerator()) { $info.EnvironmentVariables[$item.Key] = [string]$item.Value }
    return $info
}

function Get-AnnotaiServerState {
    param([Parameter(Mandatory)][string]$Root)
    $file = Join-Path $Root '.runtime\state\launcher.json'
    if (-not (Test-Path -LiteralPath $file)) { return $null }
    return (Get-Content -LiteralPath $file -Raw | ConvertFrom-Json)
}

function Test-AnnotaiOwnedProcess {
    param([Parameter(Mandatory)][string]$Root, [Parameter(Mandatory)]$State)
    $process = Get-Process -Id $State.pid -ErrorAction SilentlyContinue
    if (-not $process) { return $false }
    $expected = Get-AnnotaiCli -Root $Root
    return $process.Path -eq $expected -and $process.StartTime.ToUniversalTime().Ticks.ToString() -eq $State.started
}

function Get-AnnotaiAuthHeaders {
    param([Parameter(Mandatory)][string]$Root)
    $secret = Join-Path $Root '.runtime\state\server.password'
    if (-not (Test-Path -LiteralPath $secret)) { throw 'Private server credentials are missing.' }
    $password = [IO.File]::ReadAllText($secret).Trim()
    return @{ Authorization = 'Basic ' + [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes("opencode:$password")) }
}

function Invoke-AnnotaiLifecycleLock {
    param([string]$Root, [scriptblock]$Action)
    $hash = [Security.Cryptography.SHA256]::Create()
    try { $tag = [BitConverter]::ToString($hash.ComputeHash([Text.Encoding]::UTF8.GetBytes([IO.Path]::GetFullPath($Root).ToLowerInvariant()))).Replace('-','') } finally { $hash.Dispose() }
    $mutex = New-Object Threading.Mutex($false, "Local\Annotai-$tag")
    $acquired = $false
    try {
        try { $acquired = $mutex.WaitOne(120000) } catch [Threading.AbandonedMutexException] { $acquired = $true }
        if (-not $acquired) { throw 'Another Annotai lifecycle operation is still running.' }
        & $Action
    } finally { if ($acquired) { $mutex.ReleaseMutex() }; $mutex.Dispose() }
}

function Start-AnnotaiServer {
    param([Parameter(Mandatory)][string]$Root, [ValidateRange(1024,49151)][int]$Port = 28994)
    Invoke-AnnotaiLifecycleLock -Root $Root -Action { Start-AnnotaiServerCore -Root $Root -Port $Port }
}

function Start-AnnotaiServerCore {
    param([Parameter(Mandatory)][string]$Root, [ValidateRange(1024,49151)][int]$Port = 28994)
    Get-AnnotaiDesktopArguments -Server "http://127.0.0.1:$Port" | Out-Null
    Initialize-AnnotaiRuntime -Root $Root
    $existing = Get-AnnotaiServerState -Root $Root
    if ($existing -and (Test-AnnotaiOwnedProcess -Root $Root -State $existing)) { throw 'A private backend is already running. Stop it explicitly before starting another.' }
    $listener = New-Object Net.Sockets.TcpListener([Net.IPAddress]::Loopback, $Port)
    try { $listener.Start() } catch { throw "Port $Port is unavailable; no existing service will be reused." } finally { $listener.Stop() }
    $cli = Get-AnnotaiCli -Root $Root
    $envMap = New-AnnotaiEnvironment -Root $Root
    $bytes = New-Object byte[] 32
    $rng = [Security.Cryptography.RandomNumberGenerator]::Create()
    try { $rng.GetBytes($bytes) } finally { $rng.Dispose() }
    $password = [Convert]::ToBase64String($bytes)
    $envMap.OPENCODE_PASSWORD = $password
    $envMap.OPENCODE_SERVER_PASSWORD = $password
    $secretFile = Join-Path $Root '.runtime\state\server.password'
    # Secure the parent before creating/replacing secrets. DACL only, no SACL privilege needed.
    $stateDirectory = Join-Path $Root '.runtime\state'
    $acl = New-Object Security.AccessControl.DirectorySecurity
    $acl.SetAccessRuleProtection($true, $false)
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent().User
    $acl.AddAccessRule((New-Object Security.AccessControl.FileSystemAccessRule($identity,'FullControl','ContainerInherit,ObjectInherit','None','Allow')))
    $directoryInfo = New-Object IO.DirectoryInfo($stateDirectory)
    if ($PSVersionTable.PSVersion.Major -ge 6) { [IO.FileSystemAclExtensions]::SetAccessControl($directoryInfo,$acl) }
    else { $directoryInfo.SetAccessControl($acl) }
    [IO.File]::WriteAllText($secretFile, $password)
    $working = Join-Path $Root '.runtime\workspaces'
    $versionInfo = New-AnnotaiProcessInfo -FilePath $cli -Arguments @('--version') -WorkingDirectory $working -Environment $envMap
    $versionInfo.RedirectStandardOutput = $true
    $versionProcess = [Diagnostics.Process]::Start($versionInfo)
    $version = $versionProcess.StandardOutput.ReadToEnd().Trim()
    $versionProcess.WaitForExit()
    if ($versionProcess.ExitCode -ne 0 -or $version -notmatch '^(opencode v)?2\.6\.4$') { throw "Private CLI version mismatch: $version" }
    $info = New-AnnotaiProcessInfo -FilePath $cli -Arguments @('serve','--hostname','127.0.0.1','--port',"$Port") -WorkingDirectory $working -Environment $envMap
    $info.CreateNoWindow = $true
    $statePath = Join-Path $Root '.runtime\state\launcher.json'
    $deadline = [DateTime]::UtcNow.AddSeconds(90)
    $process = $null
    $state = $null
    try {
        $process = [Diagnostics.Process]::Start($info)
        $state = @{ pid = $process.Id; started = $process.StartTime.ToUniversalTime().Ticks.ToString(); server = "http://127.0.0.1:$Port"; version = '2.6.4'; executable = $cli; launchID = [guid]::NewGuid().ToString('N') }
        $pending = "$statePath.pending"
        $state | ConvertTo-Json | Set-Content -LiteralPath $pending -Encoding UTF8
        Move-Item -LiteralPath $pending -Destination $statePath -Force
        $headers = Get-AnnotaiAuthHeaders -Root $Root
        while ([DateTime]::UtcNow -lt $deadline) {
            if ($process.HasExited) { throw "Private backend exited with code $($process.ExitCode)." }
            try {
                $health = Invoke-RestMethod -Uri "$($state.server)/api/info" -Headers $headers -TimeoutSec 2
                # Check both authenticated health and ownership of the listening socket.
                $socket = Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction Stop
                if ($socket.OwningProcess -notcontains $process.Id) { throw 'Backend port is not owned by the private process.' }
                Write-Host "Annotai backend: $($state.server) (PID $($process.Id))"
                return [pscustomobject]$state
            } catch { if ($_.Exception.Message -like '*not owned*') { throw } }
            Start-Sleep -Milliseconds 300
        }
        throw 'Timed out waiting for the private backend. Official backend fallback is disabled.'
    } catch {
        if ($process -and -not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
        Remove-Item -LiteralPath $statePath -ErrorAction SilentlyContinue
        throw
    }
}

function Stop-AnnotaiServer {
    param([Parameter(Mandatory)][string]$Root, $ExpectedState = $null)
    Invoke-AnnotaiLifecycleLock -Root $Root -Action { Stop-AnnotaiServerCore -Root $Root -ExpectedState $ExpectedState }
}

function Stop-AnnotaiServerCore {
    param([Parameter(Mandatory)][string]$Root, $ExpectedState = $null)
    $state = Get-AnnotaiServerState -Root $Root
    if (-not $state) { Write-Host 'No Annotai backend recorded.'; return }
    if ($ExpectedState -and ($state.pid -ne $ExpectedState.pid -or $state.started -ne $ExpectedState.started -or $state.launchID -ne $ExpectedState.launchID)) {
        Write-Host 'Backend belongs to a newer launch; leaving it running.'
        return
    }
    $process = Get-Process -Id $state.pid -ErrorAction SilentlyContinue
    if ($process) {
        if (-not (Test-AnnotaiOwnedProcess -Root $Root -State $state)) { throw 'Recorded PID belongs to a different process; refusing to terminate it.' }
        $process.Kill()
        $process.WaitForExit()
        Write-Host "Stopped Annotai backend PID $($state.pid)."
    }
    Remove-Item -LiteralPath (Join-Path $Root '.runtime\state\launcher.json') -ErrorAction SilentlyContinue
}

Export-ModuleMember -Function New-AnnotaiEnvironment,Initialize-AnnotaiRuntime,Get-AnnotaiCli,Get-AnnotaiDesktopArguments,New-AnnotaiProcessInfo,Get-AnnotaiServerState,Test-AnnotaiOwnedProcess,Get-AnnotaiAuthHeaders,Start-AnnotaiServer,Stop-AnnotaiServer
