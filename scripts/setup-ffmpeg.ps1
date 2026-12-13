# Downloads the pinned BtbN FFmpeg win64 LGPL shared build into third_party/ffmpeg.
# The archive is a dated BtbN release (never `latest`) checked against its SHA-256 before
# anything is extracted: a mismatch stops the script and leaves third_party/ffmpeg as it was.
# The FFmpeg major version must match what the pinned ffmpeg-next crate supports.
#
# BtbN purges dated releases after a few weeks: when the URL below returns 404, pick a newer
# dated release of the same FFmpeg version (see README, "FFmpeg épinglé"), then update the
# pin here and in app/src-tauri/licenses/FFMPEG.md.
param(
    [string]$Version = "9.1",
    [switch]$Force
)

$ErrorActionPreference = "Stop"

# One pinned archive per supported FFmpeg version.
$pins = @{
    "9.1" = @{
        Release = "autobuild-2026-12-11-12-45"
        Name    = "ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-9.1"
        Sha256  = "95f690395357076a306699f5b13fd20fb0323a74bc0ba7a2d453be481a215a98"
    }
}

$pin = $pins[$Version]
if (-not $pin) {
    Write-Error "No pinned FFmpeg build for version $Version (pinned: $($pins.Keys -join ', '))."
    exit 1
}

$root = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $root "third_party\ffmpeg"
$name = $pin.Name
# BtbN/FFmpeg-Builds now lives at FFmpeg-Builds/FFmpeg-Builds (GitHub redirects the old name).
$url = "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/$($pin.Release)/$name.zip"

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

    $actual = (Get-FileHash -Algorithm SHA256 -Path $zip).Hash.ToLowerInvariant()
    if ($actual -ne $pin.Sha256) {
        Write-Error "SHA-256 mismatch for $name.zip: expected $($pin.Sha256), got $actual. Nothing installed."
        exit 1
    }
    Write-Host "SHA-256 OK ($actual)"

    Expand-Archive -Path $zip -DestinationPath $tmp
    $extracted = Join-Path $tmp $name
    $license = Join-Path $extracted "LICENSE.txt"
    if (-not (Test-Path $license)) {
        Write-Error "The archive has no LICENSE.txt. Nothing installed."
        exit 1
    }

    if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
    New-Item -ItemType Directory -Force (Split-Path -Parent $dest) | Out-Null
    # The archive's licence (LICENSE.txt) moves with it to third_party/ffmpeg/LICENSE.txt.
    Move-Item $extracted $dest
    Write-Host "FFmpeg $Version ($name) installed in $dest"
}
finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
