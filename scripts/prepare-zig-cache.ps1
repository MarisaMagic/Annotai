[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$cacheRoot = Join-Path $root '.runtime\home\AppData\Local\seer\ghostty-vt'
$zig = Join-Path $cacheRoot 'zig-x86_64-windows-0.17.0\zig.exe'
if (-not (Test-Path $zig)) { throw 'Run the native build once so the upstream script bootstraps its SHA256-verified Zig compiler.' }
$downloads = Join-Path $root '.tools\downloads\zig-packages'
New-Item -ItemType Directory -Force $downloads | Out-Null
$oldCache = $env:ZIG_GLOBAL_CACHE_DIR
$env:ZIG_GLOBAL_CACHE_DIR = Join-Path $cacheRoot 'zig-pkg-cache'
# Hashes copied from the pinned Ghostty source (SHA256 ed57ae...45eb4).
# Importing source via Zig retains package content verification; never rename a cache entry to a desired hash.
$packages = @(
    @('https://deps.files.ghostty.org/uucode-ea62149739404a73c202b48a33bf6dd2af4bd9b0.tar.gz','uucode-0.2.0-ZZjBPoGFVgCiflJNFc6Io8xzC67B6PA5bUkk4LT0kCxg'),
    @('https://deps.files.ghostty.org/translate_c-02ff0c523fb92a38939b04d0145c4a9602a74d56.tar.gz','translate_c-2.0.0-Q_BUWltOBwBYABF84EUL208pIFeUIwbBs29FmVBaafN5'),
    @('https://codeload.github.com/Vexu/arocc/tar.gz/d0c8c4d9c55daa7ef6e40cf0f630a5b5e900989b','aro-0.0.0-JSD1QtuBNwCASyBtNF3pqTl_W3oAJQGEVyFAtrBSE_Pa'),
    @('https://deps.files.ghostty.org/highway-66486a10623fa0d72fe91260f96c892e41aceb06.tar.gz','N-V-__8AAGmZhABbsPJLfbqrh6JTHsXhY6qCaLAQyx25e0XE'),
    @('https://deps.files.ghostty.org/wuffs-7411f488fe2e2c205c3d3b3d28638b7356522930.tar.gz','N-V-__8AAP5JWgCGP_AD0teWpa4krRvE9VPZzvviGdbmN4jI'),
    @('https://deps.files.ghostty.org/pixels-12207ff340169c7d40c570b4b6a97db614fe47e0d83b5801a932dcd44917424c8806.tar.gz','N-V-__8AADYiAAB_80AWnH1AxXC0tql9thT-R-DYO1gBqTLc'),
    @('https://deps.files.ghostty.org/zlib-1220fed0c74e1019b3ee29edae2051788b080cd96e90d56836eea857b0b966742efb.tar.gz','N-V-__8AAB0eQwD-0MdOEBmz7intriBReIsIDNlukNVoNu6o')
)
try {
    foreach ($package in $packages) {
        $url, $expected = $package
        $cached = Join-Path $env:ZIG_GLOBAL_CACHE_DIR "p\$expected"
        if ((Test-Path $cached) -or (Test-Path "$cached.tar.gz")) { Write-Host "Cached: $expected"; continue }
        $archive = Join-Path $downloads "$expected.tar.gz"
        if (-not (Test-Path $archive)) {
            & (Join-Path $env:SystemRoot 'System32\curl.exe') --fail --silent --show-error --location --retry 2 --connect-timeout 20 --max-time 180 --output "$archive.partial" $url
            if ($LASTEXITCODE -ne 0) { throw "Zig package download failed: $url" }
            Move-Item -LiteralPath "$archive.partial" -Destination $archive
        }
        $unpacked = Join-Path $downloads ([guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory $unpacked | Out-Null
        try {
            & (Join-Path $env:SystemRoot 'System32\tar.exe') -xf $archive -C $unpacked
            if ($LASTEXITCODE -ne 0) { throw "Zig package extraction failed: $archive" }
            $entries = @(Get-ChildItem -LiteralPath $unpacked -Force)
            $source = if ($entries.Count -eq 1 -and $entries[0].PSIsContainer) { $entries[0].FullName } else { $unpacked }
            $actual = @(& $zig fetch $source)
            if ($LASTEXITCODE -ne 0 -or $actual[-1].Trim() -ne $expected) { throw "Zig package hash mismatch. Expected $expected, got $actual" }
            Write-Host "Verified: $expected"
        } finally { Remove-Item -LiteralPath $unpacked -Recurse -Force }
    }
} finally { $env:ZIG_GLOBAL_CACHE_DIR = $oldCache }
Write-Host 'Pinned Ghostty package cache is ready.'
