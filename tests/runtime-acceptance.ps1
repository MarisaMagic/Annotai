[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Import-Module (Join-Path $root 'scripts\Annotai.psm1') -Force
$state = Get-AnnotaiServerState -Root $root
if (-not $state -or -not (Test-AnnotaiOwnedProcess -Root $root -State $state)) { throw 'Start the private backend before running runtime acceptance.' }
$headers = Get-AnnotaiAuthHeaders -Root $root
$base = $state.server
$sessions = Invoke-RestMethod "$base/api/session" -Headers $headers
if (@($sessions.data).Count -ne 0) { throw 'Initial private profile is not empty. This first-run acceptance check must not be used on an established profile.' }
$skills = Invoke-RestMethod "$base/api/skill" -Headers $headers
$plugins = Invoke-RestMethod "$base/api/plugin" -Headers $headers
$integrations = Invoke-RestMethod "$base/api/integration" -Headers $headers
$connected = @($integrations.data | Where-Object { @($_.connections).Count -gt 0 })
$userSkills = @($skills.data | Where-Object { $_.path -notlike 'skill://*' })
if ($userSkills.Count -ne 0) { throw 'Unexpected user Skills discovered in clean private profile.' }
$userPlugins = @($plugins.data | Where-Object { $_.source.type -ne 'builtin' })
if ($userPlugins.Count -ne 0) { throw 'Unexpected user plugins discovered in clean private profile.' }
if ($connected.Count -ne 0) { throw 'Unexpected authenticated integrations in clean private profile.' }
$configs = Invoke-RestMethod "$base/api/config" -Headers $headers
foreach ($config in $configs) {
    if (-not $config.path.StartsWith((Join-Path $root '.runtime'),[StringComparison]::OrdinalIgnoreCase)) {
        throw "Non-private configuration discovered: $($config.path)"
    }
}
$created = $null
try {
    $created = Invoke-RestMethod "$base/api/session" -Headers $headers -Method Post -ContentType 'application/json' -Body '{"title":"Annotai isolation acceptance - disposable"}'
    $id = $created.data.id
    if (-not $id) { throw 'Session creation did not return an ID.' }
    $listed = Invoke-RestMethod "$base/api/session" -Headers $headers
    if (@($listed.data | Where-Object id -EQ $id).Count -ne 1) { throw 'Private session could not be read back.' }
    $read = Invoke-RestMethod "$base/api/session/$id" -Headers $headers
    Write-Host 'Private session create/list/read succeeded without a model call.'
} finally {
    if ($created -and $created.data.id) { Invoke-RestMethod "$base/api/session/$($created.data.id)" -Headers $headers -Method Delete | Out-Null }
}
$remaining = Invoke-RestMethod "$base/api/session" -Headers $headers
if (@($remaining.data).Count -ne 0) { throw 'Disposable session was not deleted.' }
[pscustomobject]@{
    verified = (Get-Date).ToString('o')
    server = $base
    pid = $state.pid
    sessions = 0
    userSkills = 0
    builtInSkills = @($skills.data).Count
    plugins = 0
    builtInPlugins = @($plugins.data).Count
    connectedIntegrations = 0
    configPathsPrivate = $true
    sessionCrud = $true
} | ConvertTo-Json | Set-Content -Encoding UTF8 (Join-Path $root '.runtime\verification\runtime-acceptance.json')
Write-Host 'Runtime acceptance passed: blank sessions, no inherited Skills/plugins/logins, private config discovery, session CRUD.'
