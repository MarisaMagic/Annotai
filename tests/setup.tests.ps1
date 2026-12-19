$ErrorActionPreference = 'Stop'
$source = Split-Path $PSScriptRoot -Parent
$root = Join-Path ([IO.Path]::GetTempPath()) ('annotai-setup-' + [guid]::NewGuid().ToString('N'))
$powershell = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
try {
    New-Item -ItemType Directory -Force (Join-Path $root 'scripts') | Out-Null
    foreach ($name in @('setup-source.ps1','capture-baseline.ps1','Annotai.psm1','check-isolation.ps1')) { Copy-Item (Join-Path $source "scripts\$name") (Join-Path $root "scripts\$name") }
    New-Item -ItemType Directory -Force (Join-Path $root 'opencode') | Out-Null
    & git -C (Join-Path $root 'opencode') init -q -b wrong-base
    & git -C (Join-Path $root 'opencode') -c user.name=SetupTest -c user.email=setup@example.invalid commit --allow-empty -q -m 'unrelated repository'
    $child = Start-Process -FilePath $powershell -ArgumentList @('-NoProfile','-ExecutionPolicy','Bypass','-File',('"'+(Join-Path $root 'scripts\setup-source.ps1')+'"')) -Wait -PassThru -WindowStyle Hidden -RedirectStandardError (Join-Path $root 'rejected.err') -RedirectStandardOutput (Join-Path $root 'rejected.out')
    if ($child.ExitCode -eq 0) { throw 'Source initialization incorrectly accepted an unrelated existing repository.' }
    Write-Host 'PASS: setup refuses a checkout without the pinned upstream ancestor.'

    & (Join-Path $root 'scripts\capture-baseline.ps1')
    $baseline = Join-Path $root '.runtime\verification\official-baseline.json'
    if (-not (Test-Path $baseline)) { throw 'Baseline capture did not produce an artifact.' }
    $before = (Get-FileHash $baseline -Algorithm SHA256).Hash
    & (Join-Path $root 'scripts\capture-baseline.ps1')
    if ((Get-FileHash $baseline -Algorithm SHA256).Hash -ne $before) { throw 'Baseline capture overwrote existing evidence.' }
    Write-Host 'PASS: baseline capture creates evidence and preserves it on rerun.'
} finally { if (Test-Path $root) { Remove-Item -LiteralPath $root -Recurse -Force } }
Write-Host 'Setup acceptance passed.'
