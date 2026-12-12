# Prepares the current PowerShell session for building and running Raidtech Clipper.
# Usage (dot-source it): . .\scripts\dev-env.ps1
$root = Split-Path -Parent $PSScriptRoot
$ffmpegBin = Join-Path $root "third_party\ffmpeg\bin"

if (-not (Test-Path (Join-Path $ffmpegBin "avcodec-*.dll"))) {
    Write-Warning "FFmpeg not found in $ffmpegBin. Run .\scripts\setup-ffmpeg.ps1 first."
}

# libclang for bindgen (ffmpeg-sys-next), installed with `scoop install llvm`.
if (-not $env:LIBCLANG_PATH) {
    $env:LIBCLANG_PATH = Join-Path $env:USERPROFILE "scoop\apps\llvm\current\bin"
}

# FFmpeg DLLs must be found at runtime by tests and binaries.
if (-not (($env:PATH -split ';') -contains $ffmpegBin)) {
    $env:PATH = "$ffmpegBin;$env:PATH"
}
