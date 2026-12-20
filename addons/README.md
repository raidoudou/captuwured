# Captuwured add-ons

> **En bref (français).** Ce dossier contient les add-ons de la boutique de
> Captuwured. À la première version, la boutique ne propose que le webhook
> Discord (une destination de partage) ; les thèmes et les styles sont en
> pause, leur format reste décrit ici. Un add-on est un dossier avec un
> `addon.json` ; `clipper-cli addon check <dossier>` dit s'il est bon.
> Pour essayer le vôtre, empaquetez-le (`clipper-cli addon pack`) puis
> installez le fichier `.cwaddon` dans Captuwured › Add-ons › Installés ›
> « Installer depuis un fichier… » : un avertissement le signale comme non
> vérifié, c'est normal. Pour le proposer à la boutique, ouvrez une pull
> request : Raidtech le relit avant de le publier. Tout est gratuit, et
> aucun add-on n'enlève quoi que ce soit à l'application de base.

This folder holds the add-ons of the Captuwured store. Everything in the
store is free, and nothing built into Captuwured is ever moved out to an
add-on. The store is a signed catalogue: Captuwured only installs from it
what the catalogue's signature and each file's SHA-256 vouch for.

**At the first release the store holds the Discord webhook only.** Theme
and style add-ons are paused: none is published, the store has no Themes
or Styles tab and Settings › Appearance no style grid (`SHOW_STYLES` in
`app/src/settings/Appearance.svelte`). Captuwured still reads both types
(a hand install works), and the add-ons made so far are kept under the
git tag `archive/themes-styles-2026-12-20`.

## Layout

```
addons/
  sharing/<id>/      addon.json, the .sxcu file it names, preview.png (optional)
  themes/<id>/       addon.json, preview.png (none at the moment)
  languages/<id>/    addon.json, <code>.json, preview.png (optional)
  styles/<id>/       addon.json, style.css, its fonts and pictures, preview.png (none at the moment)
  fixtures/          test add-ons: never published
  catalogue-dev/     made by `addon publish`, not in git
```

None of the languages is shipped yet; `fixtures/language-test-xx` is a
small pack (a few texts in capitals) for trying a hand install.

## The add-on: `addon.json`

```json
{
  "id": "theme-sauge",
  "name": "Sauge",
  "name_fr": "Sauge",
  "type": "theme",
  "version": "1.0.0",
  "min_app": "0.1.0",
  "author": "Raidtech",
  "description": "One or two sentences, shown in the store.",
  "description_fr": "La même chose en français (optional).",
  "theme": { "modes": { "light": { "--acc": "#2E7D5B", "…": "…" } } }
}
```

- `id`: 3 to 48 characters, lower-case letters, digits and `-`, not
  starting with `-`. It never changes: a new version keeps it.
- `version` and `min_app`: `major.minor.patch`. Captuwured offers an
  update when the store has a higher `version`; it refuses an add-on whose
  `min_app` is newer than itself.
- `name_fr` and `description_fr` are shown when Captuwured is in French.
- Exactly one of `theme`, `sharing`, `language`, `style`, as `type` says.
  The type `tool` is reserved: this version of Captuwured refuses it.

### Themes (`"type": "theme"`)

A theme only changes colours. `theme.modes` has `light`, `dark` or both;
a theme with one mode shows « Light only » / « Dark only » in Settings ›
Appearance. Each mode is a map of colour tokens over the built-in Système
theme of that mode:

- **Required** in every mode: `--mica`, `--main`, `--card`, `--sub`,
  `--dialog`, `--tx`, `--mut`, `--dim`, `--acc`, `--on-acc`, `--logo`,
  `--logo-arc`, `--logo-acc`.
- **Optional** (left out: the Système value): `--line`, `--card-line`,
  `--ok`, `--ok-bg`, `--danger`, `--danger-bg`, `--field`, `--line-strong`,
  `--hover`, `--selected`, `--ctl`, `--ctl-hover`, `--ctl-line`,
  `--ctl-top`, `--ctl-bottom`, `--acc-bg`, `--scrim`, `--on-scrim`,
  `--close-bg`, `--on-close`, `--menu`, `--backdrop`.
- **Never** set by an add-on: shadows, the icon hues, the colours of the
  audio tracks, the stage of the editor. Any other token is refused.

A value is `#RGB`, `#RRGGBB`, `#RRGGBBAA` or `rgba(r, g, b, a)` (0–255,
alpha 0–1), nothing else. The logo follows the theme: `--logo` is its
mark, `--logo-arc` its arc, `--logo-acc` its dot.

`clipper-cli addon theme-from-palette docs/design/palettes.json <id>… --out
addons/themes` (or `--all`) makes themes from the logo palettes: the
ground is the window, the main colour the text, the accent the accent.
Two palettes of one name, one light and one dark (« Fluent », « Fluent
sombre »), make one theme of two modes. A palette whose accent has a
contrast under 3.0 on its ground is skipped.

### Sharing destinations (`"type": "sharing"`)

`"sharing": { "file": "Name.sxcu" }`: a ShareX custom uploader, as
Captuwured reads them in Settings › Sharing. A secret the destination needs
(a webhook address, a key) is never in the add-on: the user types it in
Settings › Sharing and Captuwured keeps it in the Windows Credential
Manager.

### Languages (`"type": "language"`)

`"language": { "code": "de", "file": "de.json" }`: a pack in the format of
`app/locales/en.json` (dotted keys, plus `_language`, its own name, and
`_code`). A key the pack lacks shows in English. English and French are
built in: a language add-on cannot be `en` or `fr`.

### Styles (`"type": "style"`)
A style changes how the app looks, never its colours (those are the theme's): `"style": { "contract": 1, "css": "style.css", "files": […] }`, an optional matching theme. What the CSS may hold, the layers, the tokens and the parts a style may target: [STYLES.md](STYLES.md).

### The preview

`preview.png`, optional: a PNG of at most 512 × 320, shown in the store
and, for a theme, nowhere else (Settings draws its own). The themes made
from the palettes draw the app in each of their modes.

## Limits

| What | At most |
|------|---------|
| A `.cwaddon` | 5 MiB |
| Files in it | 64 |
| `addon.json` | 64 KiB |
| A language pack | 512 KiB |
| A file name | 128 characters, no folders |
| `preview.png` | 512 × 320 |
| `catalogue.json` | 1 MiB |

## Making one

```powershell
cargo run -p clipper-cli -- addon check addons/themes/theme-sauge
cargo run -p clipper-cli -- addon pack addons/themes/theme-sauge --out dist
```

`check` takes a folder or a `.cwaddon` and prints `OK <id> <version>`, or
what is wrong. `pack` writes `<id>-<version>.cwaddon`: a ZIP with
`addon.json` first, then the files it names and `preview.png`.

### Trying it: the hand install

In Captuwured, Add-ons › Installed › **Install from a file…** and choose the
`.cwaddon`. Captuwured shows what it is and warns that it is not verified:
it does not come from the store and Raidtech has not checked it. Installed
this way, the add-on shows « Not verified » and never updates by itself;
install the next version of the file the same way.

### Trying the whole store

```powershell
cargo run -p clipper-cli -- addon publish addons --out addons/catalogue-dev --key crates/clipper-addons/tests/fixtures/dev.key
```

writes every add-on of this folder (not `fixtures`) with a catalogue signed
by the development key. Point Captuwured to it in `config.toml`:

```toml
[addons]
catalogue = 'X:\path\to\addons\catalogue-dev'
```

The store then reads that folder instead of the internet. The development
key is public: it is only good for this.

## Proposing an add-on

Open a pull request that adds its folder here. Raidtech reads it (the
colours, the uploader and where it sends files, the texts) before it goes
into the store; an add-on that sends anything anywhere the user did not
choose is refused.

## Publishing (Raidtech)

Once: make the release key (`clipper-cli addon keygen --out <folder outside the repository>`, it asks for a password; keep a copy of the secret half somewhere safe: a lost key means a new app release to change it), put its public half in `crates/clipper-addons/release.pub` and `RELEASE_PUBLIC_KEY` (`crates/clipper-addons/src/catalogue.rs`) and the address of the repository in `CATALOGUE_URL` (`app/src-tauri/src/commands/addons.rs`). Until then the store online refuses every catalogue: the development key is only trusted for a local store (`[addons] catalogue`).

`addon publish` with the release key (`--key`, it asks for the key's
password), then put the folder it wrote in the `captuwured-addons`
repository: `catalogue.json`, `catalogue.json.minisig`, the `.cwaddon`
files and their previews. The catalogue lists the add-ons sorted by type,
then id; publishing a new version is bumping `version` in `addon.json` and
publishing again.
