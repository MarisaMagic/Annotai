[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$destination = Join-Path $root '.runtime\verification\official-baseline.json'
if (Test-Path -LiteralPath $destination) { Write-Host 'Existing baseline preserved.'; return }
New-Item -ItemType Directory -Force (Split-Path $destination -Parent) | Out-Null
$files = @((Join-Path $HOME '.local\state\opencode\service.json'),(Join-Path $HOME '.config\opencode\opencode.json'),(Join-Path $HOME '.config\opencode\opencode.jsonc'),(Join-Path $HOME 'bin\opencode.cmd'))
$snapshot = @{
    created = (Get-Date).ToString('o')
    command = (Get-Command opencode -ErrorAction Stop).Source
    files = @($files | Where-Object { Test-Path -LiteralPath $_ } | ForEach-Object { @{ path = $_; hash = (Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash } })
}
$snapshot | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $destination -Encoding UTF8
Write-Host 'Official configuration/service file hashes and CLI resolution captured (no secret contents stored).'
