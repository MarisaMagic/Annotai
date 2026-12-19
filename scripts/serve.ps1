[CmdletBinding()]
param([ValidateRange(1024,49151)][int]$Port = 28994)
$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot 'Annotai.psm1') -Force
Start-AnnotaiServer -Root (Split-Path $PSScriptRoot -Parent) -Port $Port | Select-Object pid,server,version
