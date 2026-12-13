# Installs the pinned slim FFmpeg build (scripts/ffmpeg/, win64 LGPL shared) into third_party/ffmpeg.
# The pins (archive name, SHA-256, and where it is published) are in scripts/ffmpeg-pins.txt.
# The archive comes from its URL, or with -Archive from a local file (the output of
# scripts/build-ffmpeg.ps1, while the archive is not published). It is checked with
# Get-FileHash before anything is extracted; the install then swaps folders on the same volume,
# so a failure at any step leaves the previous third_party/ffmpeg in place. A successful install
# writes third_party/ffmpeg/PIN (the SHA-256), which the build checks
# (scripts/build/copy_ffmpeg_dlls.rs).
param(
    [string]$Version = "9.1",
    [string]$Archive,
    [switch]$Force
)

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$pinsFile = Join-Path $PSScriptRoot "ffmpeg-pins.txt"
$pin = Get-Content -LiteralPath $pinsFile |
    Where-Object { $_.Trim() -and -not $_.TrimStart().StartsWith("#") } |
    ForEach-Object {
        $f = -split $_
        [pscustomobject]@{ Version = $f[0]; Url = $f[1]; Name = $f[2]; Sha256 = $f[3].ToLowerInvariant() }
    } |
    Where-Object Version -eq $Version
if (-not $pin) {
    throw "No pinned FFmpeg build for version $Version in $pinsFile."
}

$thirdParty = Join-Path $root "third_party"
$dest = Join-Path $thirdParty "ffmpeg"
$pinPath = Join-Path $dest "PIN"
$name = $pin.Name
if ($Archive) {
    $Archive = (Resolve-Path -LiteralPath $Archive).Path
}
elseif ($pin.Url -eq "-") {
    throw "FFmpeg $Version ($name) is not published yet. Build it with .\scripts\build-ffmpeg.ps1, then run .\scripts\setup-ffmpeg.ps1 -Archive third_party\ffmpeg-build\dist\$name.zip"
}

# Leftovers of an interrupted run: an unfinished extraction goes; a previous install put aside
# with nothing in its place comes back.
Get-ChildItem -LiteralPath $thirdParty -Directory -Filter "ffmpeg.new-*" -ErrorAction SilentlyContinue |
    Remove-Item -Recurse -Force
$aside = @(Get-ChildItem -LiteralPath $thirdParty -Directory -Filter "ffmpeg.old-*" -ErrorAction SilentlyContinue)
if (-not (Test-Path -LiteralPath $dest) -and $aside.Count -eq 1) {
    Write-Host "Restoring $($aside[0].Name) left by an interrupted install"
    Rename-Item -LiteralPath $aside[0].FullName "ffmpeg"
}

if ((Test-Path -LiteralPath $dest) -and -not $Force) {
    $installed = if (Test-Path -LiteralPath $pinPath) { (Get-Content -LiteralPath $pinPath -Raw).Trim().ToLowerInvariant() }
    if ($installed -eq $pin.Sha256) {
        Write-Host "FFmpeg $Version ($name) already present in $dest (use -Force to reinstall)."
        exit 0
    }
    $what = if ($installed) { "PIN $installed" } else { "no PIN file" }
    throw "$dest is not the pinned FFmpeg build ($what, expected $($pin.Sha256)). Run .\scripts\setup-ffmpeg.ps1 -Force to replace it."
}

$id = [guid]::NewGuid()
$tmp = Join-Path ([System.IO.Path]::GetTempPath()) "clipper-ffmpeg-$id"
# On the volume of third_party, so that the swap below is two renames.
$staging = Join-Path $thirdParty "ffmpeg.new-$id"
$old = Join-Path $thirdParty "ffmpeg.old-$id"
New-Item -ItemType Directory -Force $tmp | Out-Null
try {
    $zip = Join-Path $tmp "$name.zip"
    if ($Archive) {
        Copy-Item -LiteralPath $Archive $zip
    }
    else {
        Write-Host "Downloading $($pin.Url)"
        Invoke-WebRequest -Uri $pin.Url -OutFile $zip -UseBasicParsing
    }

    $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash.ToLowerInvariant()
    if ($actual -ne $pin.Sha256) {
        throw "SHA-256 mismatch for $name.zip: expected $($pin.Sha256), got $actual. Nothing installed."
    }
    Write-Host "SHA-256 OK ($actual)"

    Expand-Archive -LiteralPath $zip -DestinationPath $staging
    $extracted = Join-Path $staging $name
    # The archive's licence (LICENSE.txt) comes along to third_party/ffmpeg/LICENSE.txt.
    if (-not (Test-Path -LiteralPath (Join-Path $extracted "LICENSE.txt"))) {
        throw "The archive has no LICENSE.txt. Nothing installed."
    }
    Set-Content -LiteralPath (Join-Path $extracted "PIN") -Value $actual -NoNewline

    $hadOld = Test-Path -LiteralPath $dest
    if ($hadOld) { Rename-Item -LiteralPath $dest (Split-Path -Leaf $old) }
    try {
        Move-Item -LiteralPath $extracted $dest
    }
    catch {
        if ($hadOld) { Rename-Item -LiteralPath $old "ffmpeg" }
        throw
    }
    if ($hadOld) { Remove-Item -LiteralPath $old -Recurse -Force -ErrorAction SilentlyContinue }
    Write-Host "FFmpeg $Version ($name) installed in $dest"
}
finally {
    Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $staging -Recurse -Force -ErrorAction SilentlyContinue
}
