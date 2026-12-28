[CmdletBinding()]
param([ValidateSet('highway','songdo')][string]$Kind='highway',[string]$Destination)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$bun=Join-Path $root '.tools/bun/bun-windows-x64/bun.exe'
if(-not (Test-Path -LiteralPath $bun -PathType Leaf)){throw 'Private Bun missing. No PATH fallback.'}
$arguments=@((Join-Path $PSScriptRoot 'annotation-example.js'),$Kind)
if($Destination){$arguments+=$Destination}
& $bun @arguments
exit $LASTEXITCODE
