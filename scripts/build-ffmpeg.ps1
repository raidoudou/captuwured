# Builds the slim FFmpeg of Raidtech Clipper (scripts/ffmpeg/) in a Docker container.
#
# 1. Downloads the archives of scripts/ffmpeg/sources.txt into third_party/ffmpeg-build/sources
#    (kept between runs) and checks their SHA-256 before anything is built.
# 2. Builds the toolchain image (scripts/ffmpeg/Dockerfile), then runs scripts/ffmpeg/build.sh.
# 3. Leaves in third_party/ffmpeg-build/dist:
#    - <name>.zip, the archive scripts/setup-ffmpeg.ps1 installs (bin, include, lib, licences);
#    - <name>-sources.tar, the sources and the recipe, attached to every public release.
#
# Then: put the SHA-256 it prints in scripts/ffmpeg-pins.txt, and install it with
#   .\scripts\setup-ffmpeg.ps1 -Archive third_party\ffmpeg-build\dist\<name>.zip -Force
#
# Needs Docker Desktop (Linux containers), running.
$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$recipe = Join-Path $PSScriptRoot "ffmpeg"
$build = Join-Path $root "third_party\ffmpeg-build"
$sources = Join-Path $build "sources"
$dist = Join-Path $build "dist"
New-Item -ItemType Directory -Force $sources, $dist | Out-Null

if (-not (Get-Command docker -ErrorAction SilentlyContinue)) {
    throw "Docker not found. Install Docker Desktop and start it."
}
docker version --format '{{.Server.Version}}' *> $null
if ($LASTEXITCODE -ne 0) { throw "Docker is not running. Start Docker Desktop and try again." }

$pins = Get-Content -LiteralPath (Join-Path $recipe "sources.txt") |
    Where-Object { $_.Trim() -and -not $_.TrimStart().StartsWith("#") } |
    ForEach-Object {
        $f = -split $_
        [pscustomobject]@{ File = $f[0]; Sha256 = $f[1].ToLowerInvariant(); Url = $f[2] }
    }
foreach ($pin in $pins) {
    $file = Join-Path $sources $pin.File
    if (-not (Test-Path -LiteralPath $file)) {
        Write-Host "Downloading $($pin.Url)"
        $part = "$file.part"
        Invoke-WebRequest -Uri $pin.Url -OutFile $part -UseBasicParsing
        Move-Item -LiteralPath $part $file -Force
    }
    $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash.ToLowerInvariant()
    if ($actual -ne $pin.Sha256) {
        Remove-Item -LiteralPath $file
        throw "SHA-256 mismatch for $($pin.File): expected $($pin.Sha256), got $actual. File removed, nothing built."
    }
}
# Only the pinned archives go into the container (and into the sources bundle).
$pinned = $pins.File
Get-ChildItem -LiteralPath $sources -File | Where-Object { $_.Name -notin $pinned } | Remove-Item

# The image tag follows the Dockerfile: a changed toolchain is a new image.
$dockerfile = Join-Path $recipe "Dockerfile"
$tag = "raidtech-ffmpeg-builder:" + (Get-FileHash -Algorithm SHA256 -LiteralPath $dockerfile).Hash.Substring(0, 12).ToLowerInvariant()
docker build -t $tag $recipe
if ($LASTEXITCODE -ne 0) { throw "docker build failed." }

docker run --rm `
    -v "${sources}:/src:ro" `
    -v "${recipe}:/recipe:ro" `
    -v "${dist}:/out" `
    $tag bash /recipe/build.sh
if ($LASTEXITCODE -ne 0) { throw "The FFmpeg build failed (see above)." }

Get-ChildItem -LiteralPath $dist -Filter "*.zip" | ForEach-Object {
    $sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $_.FullName).Hash.ToLowerInvariant()
    Write-Host ""
    Write-Host "$($_.Name)  $([math]::Round($_.Length / 1MB, 1)) MiB"
    Write-Host "SHA-256 $sha"
}
