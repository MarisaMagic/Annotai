[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot 'Annotai.psm1') -Force
Stop-AnnotaiServer -Root (Split-Path $PSScriptRoot -Parent)
