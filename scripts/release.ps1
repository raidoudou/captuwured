# Builds a release of Captuwured: the signed NSIS installer, the signature
# the updater checks, and latest.json, the file the installed apps read to
# find the new version (tauri-plugin-updater, endpoint in tauri.conf.json).
#
#   .\scripts\release.ps1
#
# Asks for the password of the update key (C:\Users\raid\captuwured-keys\
# updater.key, never in the repo). Writes everything to attach to the GitHub
# release in target\release-files\:
#   Captuwured_<version>_x64-setup.exe, its .sig, latest.json, and the
#   plugin of the Stream Deck
# The release must be tagged v<version>: latest.json points there, and the
# apps read the one of the latest release.

param(
    [string]$Key = 'C:\Users\raid\captuwured-keys\updater.key',
    [string]$Repo = 'raidoudou/captuwured',
    # Builds the key of YouTube in (CAPTUWURED_YOUTUBE_CLIENT). Only once
    # Google has verified the app: before that, it refuses everybody but the
    # test users.
    [switch]$YouTube
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$app = Join-Path $root 'app'
$version = (Get-Content (Join-Path $app 'package.json') -Raw | ConvertFrom-Json).version

if (-not (Test-Path $Key)) { throw "Update key not found: $Key" }

# The pinned FFmpeg, and the environment of the build (docs/guide.md).
& (Join-Path $PSScriptRoot 'setup-ffmpeg.ps1')
if ($LASTEXITCODE) { throw "setup-ffmpeg.ps1 failed ($LASTEXITCODE)" }
. (Join-Path $PSScriptRoot 'dev-env.ps1')

if (-not $YouTube) {
    Remove-Item Env:CAPTUWURED_YOUTUBE_CLIENT -ErrorAction SilentlyContinue
} elseif (-not $env:CAPTUWURED_YOUTUBE_CLIENT) {
    throw '-YouTube needs CAPTUWURED_YOUTUBE_CLIENT, the path of the key given by Google'
}

$secure = Read-Host "Password of the update key" -AsSecureString
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content $Key -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = [Net.NetworkCredential]::new('', $secure).Password
try {
    Push-Location $app
    npm run tauri build
    if ($LASTEXITCODE -ne 0) { throw "tauri build failed ($LASTEXITCODE)" }
} finally {
    Pop-Location
    Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY, Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue
}

$nsis = Join-Path $root 'target\release\bundle\nsis'
$installer = Join-Path $nsis "Captuwured_${version}_x64-setup.exe"
$signature = "$installer.sig"
if (-not (Test-Path $signature)) { throw "No signature next to $installer" }

# What's new, in English: the first section of docs/release/notes.md.
$notes = Get-Content (Join-Path $root 'docs\release\notes.md')
$start = [array]::IndexOf($notes, "## What's new")
$news = @()
if ($start -ge 0) {
    for ($i = $start + 1; $i -lt $notes.Count -and -not $notes[$i].StartsWith('## '); $i++) { $news += $notes[$i] }
}

$name = Split-Path $installer -Leaf
$latest = [ordered]@{
    version   = $version
    # Shown as plain text by the app: no Markdown marks.
    notes     = (($news -join "`n") -replace '\*\*', '' -replace '`', '').Trim()
    pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
    platforms = [ordered]@{
        'windows-x86_64' = [ordered]@{
            signature = (Get-Content $signature -Raw).Trim()
            url       = "https://github.com/$Repo/releases/download/v$version/$name"
        }
    }
}

# The plugin of the Stream Deck.
$deck = Join-Path $root 'streamdeck'
npm --prefix $deck ci
if ($LASTEXITCODE -ne 0) { throw "npm ci of the Stream Deck plugin failed ($LASTEXITCODE)" }
npm --prefix $deck run pack
if ($LASTEXITCODE -ne 0) { throw "packing the Stream Deck plugin failed ($LASTEXITCODE)" }
$plugin = Join-Path $deck 'dist\xyz.raidtech.captuwured.streamDeckPlugin'

$out = Join-Path $root 'target\release-files'
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item $installer, $signature, $plugin $out
[IO.File]::WriteAllText((Join-Path $out 'latest.json'), ($latest | ConvertTo-Json -Depth 5), [Text.UTF8Encoding]::new($false))

Write-Host "Release files in $out"
Get-ChildItem $out | ForEach-Object { Write-Host "  $($_.Name)" }
Write-Host "SHA-256 $name : $((Get-FileHash $installer -Algorithm SHA256).Hash)"
