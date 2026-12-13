# Fills a folder with a test library for the app's measurements: small valid
# MP4 clips and PNG screenshots, in one folder per game, named the app's way
# (`<Jeu> AAAA-MM-JJ HH-MM-SS.mp4|png`). One clip and one screenshot are made
# per game with the full `ffmpeg` tool of the PATH (scoop install ffmpeg: the
# slim FFmpeg of third_party has no tool, no lavfi and no text), then copied
# under other names.
# Usage: .\scripts\new-test-library.ps1 -Root <dossier> [-Count 1000]
param(
    [Parameter(Mandatory)][string]$Root,
    [int]$Count = 1000,
    [string[]]$Games = @("Star Citizen", "ARC Raiders", "Helldivers 2", "Cyberpunk 2077", "Bureau"),
    # Share of screenshots among the media.
    [double]$ScreenshotShare = 0.2
)
$ErrorActionPreference = "Stop"
$ffmpeg = (Get-Command ffmpeg -ErrorAction SilentlyContinue).Source
if (-not $ffmpeg) { throw "The ffmpeg tool is not on the PATH. Install it with: scoop install ffmpeg" }

$colors = @("red", "green", "blue", "orange", "purple", "teal", "gray")
$start = Get-Date "2026-01-01 12:00:00"
$perGame = [math]::Ceiling($Count / $Games.Count)
$made = 0
for ($g = 0; $g -lt $Games.Count -and $made -lt $Count; $g++) {
    $game = $Games[$g]
    $dir = Join-Path $Root $game
    New-Item -ItemType Directory -Force $dir | Out-Null
    $color = $colors[$g % $colors.Count]
    # 3 s of 640x360 at 30 fps, mpeg4 (always in the FFmpeg build).
    $clip = Join-Path $dir "_template.mp4"
    $shot = Join-Path $dir "_template.png"
    & $ffmpeg -v error -y -f lavfi -i "testsrc2=size=640x360:rate=30:duration=3,drawbox=c=$($color)@0.5:t=fill" `
        -pix_fmt yuv420p -c:v mpeg4 -q:v 5 $clip
    if ($LASTEXITCODE -ne 0) { throw "ffmpeg failed on the clip of $game" }
    & $ffmpeg -v error -y -f lavfi -i "color=c=$($color):size=1280x720,drawtext=text='$game':fontsize=64:x=40:y=40" `
        -frames:v 1 $shot 2>$null
    if ($LASTEXITCODE -ne 0) {
        # No drawtext (no fontconfig): a plain colour.
        & $ffmpeg -v error -y -f lavfi -i "color=c=$($color):size=1280x720" -frames:v 1 $shot
        if ($LASTEXITCODE -ne 0) { throw "ffmpeg failed on the screenshot of $game" }
    }
    for ($i = 0; $i -lt $perGame -and $made -lt $Count; $i++) {
        $taken = $start.AddMinutes(37 * $made)
        $isShot = ($i % [math]::Max(1, [math]::Round(1 / $ScreenshotShare))) -eq 0
        $ext = if ($isShot) { "png" } else { "mp4" }
        $name = "{0} {1:yyyy-MM-dd HH-mm-ss}.{2}" -f $game, $taken, $ext
        $target = Join-Path $dir $name
        Copy-Item $(if ($isShot) { $shot } else { $clip }) $target
        (Get-Item $target).LastWriteTime = $taken
        $made++
    }
    Remove-Item $clip, $shot
}
Write-Output "$made media written under $Root"
