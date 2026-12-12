# Downloads the BtbN FFmpeg win64 LGPL shared build into third_party/ffmpeg.
# The FFmpeg major version must match what the pinned ffmpeg-next crate supports.
param(
    [string]$Version = "9.1",
    [switch]$Force
)

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $root "third_party\ffmpeg"
$name = "ffmpeg-n$Version-latest-win64-lgpl-shared-$Version"
$url = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/$name.zip"

if ((Test-Path (Join-Path $dest "bin\avcodec-*.dll")) -and -not $Force) {
    Write-Host "FFmpeg already present in $dest (use -Force to reinstall)."
    exit 0
}

$tmp = Join-Path ([System.IO.Path]::GetTempPath()) "clipper-ffmpeg-$([guid]::NewGuid())"
New-Item -ItemType Directory -Force $tmp | Out-Null
try {
    $zip = Join-Path $tmp "$name.zip"
    Write-Host "Downloading $url"
    Invoke-WebRequest -Uri $url -OutFile $zip -UseBasicParsing
    Expand-Archive -Path $zip -DestinationPath $tmp

    if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
    New-Item -ItemType Directory -Force (Split-Path -Parent $dest) | Out-Null
    Move-Item (Join-Path $tmp $name) $dest
    Write-Host "FFmpeg $Version installed in $dest"
}
finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
