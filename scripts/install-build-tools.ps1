[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$downloads = Join-Path $root '.tools\downloads'
New-Item -ItemType Directory -Force $downloads | Out-Null
$installer = Join-Path $downloads 'vs_BuildTools.exe'
& (Join-Path $env:SystemRoot 'System32\curl.exe') --fail --location --silent --show-error --connect-timeout 30 --max-time 300 --output $installer 'https://aka.ms/vs/17/release/vs_BuildTools.exe'
if ($LASTEXITCODE -ne 0) { throw 'Build Tools bootstrapper download failed.' }
$signature = Get-AuthenticodeSignature -LiteralPath $installer
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'Microsoft Corporation') {
    throw 'Build Tools bootstrapper does not have a valid Microsoft signature.'
}
$arguments = @('--passive', '--wait', '--norestart', '--nocache', '--installPath', '"D:\BuildTools\Annotai"', '--add', 'Microsoft.VisualStudio.Workload.VCTools', '--add', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64', '--add', 'Microsoft.VisualStudio.Component.Windows11SDK.26100', '--add', 'Microsoft.VisualStudio.Component.VC.CMake.Project')
Write-Host 'Installing Microsoft C++ Build Tools and Windows SDK. Windows may request elevation.'
$process = Start-Process -FilePath $installer -ArgumentList $arguments -Wait -PassThru
if ($process.ExitCode -notin @(0, 3010)) { throw "Build Tools installer exited with $($process.ExitCode)." }
if ($process.ExitCode -eq 3010) { Write-Warning 'Build Tools installation requests a Windows restart.' }
Write-Host 'Build Tools installer completed. Verify the installed components with scripts/doctor.ps1.'
