[CmdletBinding()]
param([switch]$InstallBuildTools)
$ErrorActionPreference = 'Stop'
& (Join-Path $PSScriptRoot 'capture-baseline.ps1')
& (Join-Path $PSScriptRoot 'setup-source.ps1')
& (Join-Path $PSScriptRoot 'install-local-tools.ps1')
if ($InstallBuildTools) { & (Join-Path $PSScriptRoot 'install-build-tools.ps1') }
Import-Module (Join-Path $PSScriptRoot 'Annotai.psm1') -Force
Initialize-AnnotaiRuntime -Root (Split-Path $PSScriptRoot -Parent)
& (Join-Path $PSScriptRoot 'doctor.ps1') -PrerequisitesOnly
