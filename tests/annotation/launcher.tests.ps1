$ErrorActionPreference = 'Stop'
Import-Module (Join-Path (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent) 'scripts/Annotai.psm1') -Force
$root = Join-Path $env:TEMP ('annotai-annotation-test-' + [guid]::NewGuid().ToString('N'))
$failures = 0
$checks = 0
function Check([bool]$Condition, [string]$Message) {
    $script:checks++
    if (-not $Condition) { $script:failures++; Write-Host "FAIL: $Message" }
    else { Write-Host "PASS: $Message" }
}
try {
    # Break caught: annotation becomes implicit or changes the explicit backend contract.
    $plain = @(Get-AnnotaiDesktopArguments -Server 'http://127.0.0.1:28994')
    Check (($plain -join '|') -eq '--live|--server|http://127.0.0.1:28994|--no-local-server') 'default desktop arguments remain unchanged and annotation stays opt-in'
    $rejected = $false
    try { Get-AnnotaiDesktopArguments -Server 'http://127.0.0.1:28994' -Root $root -Annotation | Out-Null } catch { $rejected = $_.Exception.Message -like '*Annotation plugin*missing*' }
    Check $rejected 'missing annotation plugin fails with an actionable error'

    # Break caught: arbitrary ambient plugin path overrides the trusted repository plugin.
    $plugin = Join-Path $root 'annotation/gui'
    New-Item -ItemType Directory -Force -Path $plugin | Out-Null
    foreach ($file in @('plugin.toml','init.js','panel.js','viewport.js','canvas.js','interaction.js','gallery.js','categories.js','bridge.js','agent_bridge.js','tools.js','notifications.js','project_state.js','actions.js','locales/en.json','locales/zh-CN.json')) {
        $path = Join-Path $plugin $file
        New-Item -ItemType Directory -Force -Path (Split-Path $path -Parent) | Out-Null
        [IO.File]::WriteAllText($path, 'fixture')
    }
    $enabled = @()
    $core = Join-Path $root '.runtime/annotation-core/target/debug/annotai-core.exe'
    $missingCore = $false
    try { Get-AnnotaiDesktopArguments -Server 'http://127.0.0.1:28994' -Root $root -Annotation | Out-Null } catch { $missingCore = $_.Exception.Message -like '*Annotation core*missing*' }
    Check $missingCore 'production annotation refuses missing fixed core before backend startup'
    New-Item -ItemType Directory -Force -Path (Split-Path $core -Parent) | Out-Null
    [IO.File]::WriteAllText($core, 'fixture')
    try { $enabled = @(Get-AnnotaiDesktopArguments -Server 'http://127.0.0.1:28994' -Root $root -Annotation) } catch { Write-Host $_.Exception.Message }
    Check (($enabled -join '|') -eq ($plain -join '|') + '|--plugin-dir|' + [IO.Path]::GetFullPath($plugin) + '|--annotai-core|' + [IO.Path]::GetFullPath($core)) 'opt-in adds fixed absolute plugin and core paths after original server arguments'
    $private = New-AnnotaiEnvironment -Root $root -Inherited @{ PATH=$env:PATH; SystemRoot=$env:SystemRoot; ANNOTAI_PLUGIN_DIR='C:\untrusted'; RUNE_PLUGIN_DIR='C:\untrusted'; OPENCODE_PLUGIN_DIR='C:\untrusted'; OPENCODE_CONFIG_CONTENT='{"plugins":["untrusted"]}' }
    Check (-not $private.ContainsKey('ANNOTAI_PLUGIN_DIR') -and -not $private.ContainsKey('RUNE_PLUGIN_DIR') -and -not $private.ContainsKey('OPENCODE_PLUGIN_DIR') -and -not $private.ContainsKey('OPENCODE_CONFIG_CONTENT')) 'ambient plugin and inline configuration overrides are not inherited'
    Remove-Item -LiteralPath (Join-Path $plugin 'panel.js')
    $incomplete = $false
    try { Get-AnnotaiDesktopArguments -Server 'http://127.0.0.1:28994' -Root $root -Annotation | Out-Null } catch { $incomplete = $_.Exception.Message -like '*Annotation plugin*missing*' }
    Check $incomplete 'incomplete annotation plugin fails before startup'
    [IO.File]::WriteAllText((Join-Path $plugin 'panel.js'), 'fixture')
    Remove-Item -LiteralPath (Join-Path $plugin 'viewport.js')
    $missingViewport = $false
    try { Get-AnnotaiDesktopArguments -Server 'http://127.0.0.1:28994' -Root $root -Annotation | Out-Null } catch { $missingViewport = $_.Exception.Message -like '*Annotation plugin*missing*' }
    Check $missingViewport 'missing viewport dependency fails before startup'
} finally { if (Test-Path -LiteralPath $root) { Remove-Item -LiteralPath $root -Recurse -Force } }
if ($failures) { throw "$failures of $checks annotation launcher checks failed." }
Write-Host "$checks annotation launcher checks passed."
