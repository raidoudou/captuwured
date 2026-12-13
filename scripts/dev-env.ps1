# Prepares the current PowerShell session for building and running Raidtech Clipper.
# Usage (dot-source it): . .\scripts\dev-env.ps1
# Dot-sourced: errors go through Write-Error + return, never exit (it would close the session).
$root = Split-Path -Parent $PSScriptRoot
$ffmpegBin = Join-Path $root "third_party\ffmpeg\bin"

# Node.js >= 22 and npm for the app front end (app/).
$node = Get-Command node -ErrorAction SilentlyContinue
if (-not $node) {
    Write-Error "Node.js not found. Install Node.js 22 or later (https://nodejs.org) and open a new session."
    return
}
$nodeVersion = (& node -v) -replace '^v', ''
$nodeMajor = 0
[void][int]::TryParse(($nodeVersion -split '\.')[0], [ref]$nodeMajor)
if ($nodeMajor -lt 22) {
    Write-Error "Node.js $nodeVersion is too old: version 22 or later is required."
    return
}
if (-not (Get-Command npm -ErrorAction SilentlyContinue)) {
    Write-Error "npm not found. It ships with Node.js: reinstall Node.js 22 or later."
    return
}

if (-not (Test-Path (Join-Path $ffmpegBin "avcodec-*.dll"))) {
    Write-Warning "FFmpeg not found in $ffmpegBin. Run .\scripts\setup-ffmpeg.ps1 first (see README)."
}
# The tests run the full ffmpeg and ffprobe tools: the slim DLLs of third_party come without them.
foreach ($tool in "ffmpeg", "ffprobe") {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        Write-Warning "$tool not found on the PATH: the tests need it. Install it with: scoop install ffmpeg"
    }
}

# libclang for bindgen (ffmpeg-sys-next), installed with `scoop install llvm`.
# An LIBCLANG_PATH already set is kept.
if (-not $env:LIBCLANG_PATH) {
    $llvmBin = $null
    if (Get-Command scoop -ErrorAction SilentlyContinue) {
        $prefix = (& scoop prefix llvm 2>$null | Select-Object -First 1)
        if ($prefix -and (Test-Path $prefix)) {
            $llvmBin = Join-Path $prefix "bin"
        }
    }
    if (-not $llvmBin -and $env:SCOOP) {
        $llvmBin = Join-Path $env:SCOOP "apps\llvm\current\bin"
    }
    if (-not $llvmBin -or -not (Test-Path $llvmBin)) {
        $llvmBin = "C:\Program Files\LLVM\bin"
    }
    $env:LIBCLANG_PATH = $llvmBin
}
if (-not (Test-Path (Join-Path $env:LIBCLANG_PATH "libclang.dll"))) {
    Write-Warning "libclang.dll not found in $env:LIBCLANG_PATH. Install LLVM (scoop install llvm) or set LIBCLANG_PATH."
}

# FFmpeg DLLs must be found at runtime by tests and binaries.
if (-not (($env:PATH -split ';') -contains $ffmpegBin)) {
    $env:PATH = "$ffmpegBin;$env:PATH"
}
