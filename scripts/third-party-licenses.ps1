# Writes app/src-tauri/licenses/THIRD-PARTY.txt: the licences of the third-party code shipped in
# the installer, i.e. the Rust crates compiled into raidtech-clipper.exe (normal dependencies,
# Windows x64, workspace crates excluded) and the npm packages bundled into the front end (read from
# the source maps of a throwaway Vite build). FFmpeg is covered separately (FFMPEG.md).
# Nothing is downloaded: cargo runs with --locked --offline and npm packages come from app/node_modules.
# Run from a session prepared with scripts/dev-env.ps1, after `npm ci` in app/.

#
# A crate that ships no licence file takes scripts/licenses-overrides/<crate>.txt, copied from its
# official repository (Cargo metadata `repository`):
#   alloc-stdlib       https://github.com/dropbox/rust-alloc-no-stdlib/blob/master/LICENSE
#   webview2-com*      https://github.com/wravery/webview2-rs/blob/main/LICENSE
# An npm package without one takes scripts/licenses-overrides/npm/<package>.txt:
#   @tauri-apps/plugin-dialog  LICENSE_MIT of the tauri-plugin-dialog crate, same version and
#                              repository (https://github.com/tauri-apps/plugins-workspace)
# A crate or package with neither stops the script, unless listed in $noNoticeNeeded below.

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$app = Join-Path $root "app"
$out = Join-Path $app "src-tauri\licenses\THIRD-PARTY.txt"
$overrides = Join-Path $PSScriptRoot "licenses-overrides"
$licenseFile = '^(licen[cs]e|copying|notice|unlicense)([-._].*)?$'

# Crates without a licence file whose licence needs no copy of a notice here.
$noNoticeNeeded = @{
    "ffmpeg-sys-next" = "WTFPL : aucune notice exigée"
    "selectors"       = "MPL-2.0 : texte de la licence plus bas (cssparser), sources dans le dépôt indiqué"
}

function Get-LicenseTexts([string]$dir) {
    Get-ChildItem -LiteralPath $dir -File |
        Where-Object { $_.Name -match $licenseFile -and $_.Extension -ne ".spdx" } |
        Sort-Object Name |
        ForEach-Object {
            [pscustomobject]@{
                File = $_.Name
                Text = ((Get-Content -LiteralPath $_.FullName -Raw) -replace "`r`n", "`n").Trim()
            }
        }
}

# --- Rust crates -----------------------------------------------------------------------------
Push-Location $root
try {
    $json = cargo metadata --format-version 1 --locked --offline --filter-platform x86_64-pc-windows-msvc
    if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed" }
}
finally { Pop-Location }
$meta = $json | ConvertFrom-Json -Depth 100

$packages = @{}
foreach ($p in $meta.packages) { $packages[$p.id] = $p }
$nodes = @{}
foreach ($n in $meta.resolve.nodes) { $nodes[$n.id] = $n }
$members = [System.Collections.Generic.HashSet[string]]::new([string[]]$meta.workspace_members)

$appId = ($meta.packages | Where-Object name -eq "raidtech-clipper").id
$seen = [System.Collections.Generic.HashSet[string]]::new()
$queue = [System.Collections.Generic.Queue[string]]::new()
$queue.Enqueue($appId)
while ($queue.Count -gt 0) {
    $id = $queue.Dequeue()
    foreach ($dep in $nodes[$id].deps) {
        # Normal dependencies only: build scripts and dev-dependencies are not shipped.
        if (-not ($dep.dep_kinds | Where-Object { $null -eq $_.kind })) { continue }
        if ($seen.Add($dep.pkg)) { $queue.Enqueue($dep.pkg) }
    }
}

$components = @()
foreach ($id in $seen) {
    if ($members.Contains($id)) { continue }
    $p = $packages[$id]
    $texts = @(Get-LicenseTexts (Split-Path -Parent $p.manifest_path))
    if ($texts.Count -eq 0) {
        $override = Join-Path $overrides "$($p.name).txt"
        if (Test-Path -LiteralPath $override) {
            $texts = @([pscustomobject]@{
                    File = "licence du dépôt, scripts/licenses-overrides/$($p.name).txt"
                    Text = ((Get-Content -LiteralPath $override -Raw) -replace "`r`n", "`n").Trim()
                })
        }
        elseif (-not $noNoticeNeeded.ContainsKey($p.name)) {
            throw "$($p.name) $($p.version) ships no licence file: add scripts/licenses-overrides/$($p.name).txt from its repository ($($p.repository))."
        }
    }
    $components += [pscustomobject]@{
        Kind    = "crate"
        Name    = $p.name
        Version = $p.version
        License = if ($p.license) { $p.license } else { "voir le fichier de licence" }
        Url     = if ($p.repository) { $p.repository } else { "https://crates.io/crates/$($p.name)" }
        Texts   = $texts
    }
}

# The Rust standard library, compiled into every Rust executable.
$sysroot = (rustc --print sysroot).Trim()
$rustLicenses = Join-Path $sysroot "share\doc\rust\licenses"
$rustVersion = ((rustc --version) -split ' ')[1]
$stdTexts = @([pscustomobject]@{
        File = "notice"
        Text = "Copyright (c) The Rust Project Contributors`n`nThe Rust standard library is dual-licensed under the MIT license and the Apache License, Version 2.0 (texts below); some of its dependencies carry their own notices, listed in COPYRIGHT-library.html of the Rust documentation (https://github.com/rust-lang/rust/blob/master/COPYRIGHT-library)."
    })
foreach ($f in "MIT.txt", "Apache-2.0.txt") {
    $stdTexts += [pscustomobject]@{
        File = $f
        Text = ((Get-Content -LiteralPath (Join-Path $rustLicenses $f) -Raw) -replace "`r`n", "`n").Trim()
    }
}
$components += [pscustomobject]@{
    Kind    = "crate"
    Name    = "std (bibliothèque standard de Rust)"
    Version = $rustVersion
    License = "MIT OR Apache-2.0"
    Url     = "https://github.com/rust-lang/rust"
    Texts   = $stdTexts
}

# --- npm packages ----------------------------------------------------------------------------
$tmp = Join-Path ([System.IO.Path]::GetTempPath()) "clipper-licenses-$([guid]::NewGuid())"
Push-Location $app
try {
    npx vite build --sourcemap --outDir $tmp --emptyOutDir --logLevel error
    if ($LASTEXITCODE -ne 0) { throw "vite build failed" }
    $npmNames = Get-ChildItem -LiteralPath $tmp -Recurse -Filter *.map |
        ForEach-Object { (Get-Content -LiteralPath $_.FullName -Raw | ConvertFrom-Json).sources } |
        ForEach-Object { if ($_ -match 'node_modules/((@[^/]+/)?[^/]+)/') { $Matches[1] } } |
        Sort-Object -Unique
}
finally {
    Pop-Location
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
foreach ($name in $npmNames) {
    $dir = Join-Path $app "node_modules\$name"
    $pkg = Get-Content -LiteralPath (Join-Path $dir "package.json") -Raw | ConvertFrom-Json
    $repo = if ($pkg.repository.url) { $pkg.repository.url } elseif ($pkg.repository) { $pkg.repository } else { "https://www.npmjs.com/package/$name" }
    $texts = @(Get-LicenseTexts $dir)
    if ($texts.Count -eq 0) {
        $override = Join-Path $overrides "npm\$name.txt"
        if (-not (Test-Path -LiteralPath $override)) {
            throw "npm package $name $($pkg.version) ships no licence file: add scripts/licenses-overrides/npm/$name.txt from its repository ($repo)."
        }
        $texts = @([pscustomobject]@{
                File = "licence du dépôt, scripts/licenses-overrides/npm/$name.txt"
                Text = ((Get-Content -LiteralPath $override -Raw) -replace "`r`n", "`n").Trim()
            })
    }
    $components += [pscustomobject]@{
        Kind    = "npm"
        Name    = $name
        Version = $pkg.version
        License = $pkg.license
        Url     = $repo
        Texts   = $texts
    }
}

# --- Output ----------------------------------------------------------------------------------
$components = $components | Sort-Object Kind, Name, { [string]$_.Version }
$sb = [System.Text.StringBuilder]::new()
$line = "=" * 78
[void]$sb.AppendLine("Raidtech Clipper : licences des composants tiers")
[void]$sb.AppendLine("Généré par scripts/third-party-licenses.ps1 (ne pas modifier à la main).")
[void]$sb.AppendLine("")
[void]$sb.AppendLine("Raidtech Clipper est sous GPL-3.0-or-later (LICENSE). FFmpeg, chargé en DLL, est décrit")
[void]$sb.AppendLine("dans FFMPEG.md (LGPL-2.1-or-later, avec dav1d, zlib, Opus, libwebp et les en-têtes AMF). Ce fichier liste les crates Rust")
[void]$sb.AppendLine("compilées dans raidtech-clipper.exe et les paquets npm inclus dans l'interface, puis le")
[void]$sb.AppendLine("texte de leurs licences (chaque texte identique n'est donné qu'une fois).")

foreach ($kind in @(@("crate", "Crates Rust"), @("npm", "Paquets npm"))) {
    $list = @($components | Where-Object Kind -eq $kind[0])
    [void]$sb.AppendLine("").AppendLine($line).AppendLine("$($kind[1]) ($($list.Count))").AppendLine($line)
    foreach ($c in $list) {
        [void]$sb.AppendLine("$($c.Name) $($c.Version) : $($c.License) ($($c.Url))")
    }
}

# Identical texts are written once, under the list of the components that carry them.
$groups = [ordered]@{}
foreach ($c in $components) {
    if ($c.Texts.Count -eq 0) {
        $key = "(aucun fichier de licence dans le paquet ; $($noNoticeNeeded[$c.Name]))"
        if (-not $groups.Contains($key)) { $groups[$key] = [System.Collections.Generic.List[string]]::new() }
        $groups[$key].Add("$($c.Name) $($c.Version)")
        continue
    }
    foreach ($t in $c.Texts) {
        if (-not $groups.Contains($t.Text)) { $groups[$t.Text] = [System.Collections.Generic.List[string]]::new() }
        $groups[$t.Text].Add("$($c.Name) $($c.Version) ($($t.File))")
    }
}
[void]$sb.AppendLine("").AppendLine($line).AppendLine("Textes des licences").AppendLine($line)
foreach ($text in $groups.Keys) {
    [void]$sb.AppendLine("")
    [void]$sb.AppendLine("-" * 78)
    foreach ($who in $groups[$text]) { [void]$sb.AppendLine($who) }
    [void]$sb.AppendLine("-" * 78)
    [void]$sb.AppendLine($text)
}

$content = $sb.ToString() -replace "`r`n", "`n"
[System.IO.File]::WriteAllText($out, $content, [System.Text.UTF8Encoding]::new($false))
$crates = @($components | Where-Object Kind -eq "crate").Count
$npm = @($components | Where-Object Kind -eq "npm").Count
$missing = @($components | Where-Object { $_.Texts.Count -eq 0 }).Count
Write-Host "Wrote $out ($crates crates, $npm npm packages, $missing without a licence file)"
