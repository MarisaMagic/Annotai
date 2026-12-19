[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$checkout = Join-Path $root 'opencode'
$sha = 'a448ad5c1c124f63b3395a2099a9f19269282247'
if (-not (Test-Path -LiteralPath (Join-Path $checkout '.git')) -and (Test-Path -LiteralPath (Join-Path $root '.gitmodules'))) {
    $entry = & git -C $root ls-files --stage -- opencode
    if ($LASTEXITCODE -ne 0 -or $entry -notmatch '^160000 ') { throw 'Source submodule is not recorded in the parent repository index.' }
    & git -C $root submodule update --init -- opencode
    if ($LASTEXITCODE -ne 0) { throw 'Source submodule initialization failed. Check GitHub access; upstream fallback would lose the Annotai changes.' }
}
if (Test-Path -LiteralPath (Join-Path $checkout '.git')) {
    $current = & git -C $checkout rev-parse HEAD
    if ($LASTEXITCODE -ne 0) { throw 'Existing source repository cannot be read.' }
    & git -C $checkout merge-base --is-ancestor $sha HEAD
    if ($LASTEXITCODE -ne 0) { throw 'Existing source HEAD does not descend from the approved upstream commit. Refusing to call it the pinned checkout.' }
    Write-Host "Existing checkout: $current. It will not be overwritten."
    return
}
if (Test-Path -LiteralPath $checkout) { throw 'Source directory already exists and is not a Git checkout. Inspect it manually; refusing to overwrite.' }
& git -c http.version=HTTP/1.1 clone --depth 1 --branch v2.6.4 --single-branch https://github.com/anomalyco/opencode.git $checkout
if ($LASTEXITCODE -ne 0) { throw 'Git clone failed. Check your download proxy; no unverified archive fallback is performed.' }
$actual = & git -C $checkout rev-parse HEAD
if ($actual -ne $sha) { throw "Pinned source mismatch: $actual" }
& git -C $checkout switch -c annotai/dev
if ($LASTEXITCODE -ne 0) { throw 'Could not create annotai/dev branch.' }
& git -C $checkout remote rename origin upstream
& git -C $checkout config remote.upstream.fetch '+refs/heads/*:refs/remotes/upstream/*'
Write-Host "Source prepared at $checkout"
