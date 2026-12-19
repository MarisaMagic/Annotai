[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$target = Join-Path $root 'Start-Annotai.cmd'
$icon = Join-Path $root 'opencode\packages\desktop\apps\desktop\assets\annotai\icon.ico'
foreach ($file in @($target, $icon)) {
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing: $file" }
}
$desktop = [Environment]::GetFolderPath('DesktopDirectory')
$path = Join-Path $desktop 'Annotai.lnk'
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut($path)
if ((Test-Path -LiteralPath $path) -and ($link.TargetPath -ne $target -or $link.Arguments)) {
    throw "An unrelated shortcut already exists: $path"
}
$link.TargetPath = $target
$link.WorkingDirectory = $root
$link.IconLocation = "$icon,0"
$link.Description = 'Annotai'
$link.Save()
$saved = $shell.CreateShortcut($path)
if ($saved.TargetPath -ne $target -or $saved.WorkingDirectory -ne $root -or $saved.Arguments -or
    ($saved.IconLocation -replace ',\s*0$', '') -ne $icon) { throw 'Shortcut verification failed.' }
Write-Host "Verified shortcut: $path -> $target"
