# Add-ons, part 1: the foundation (store, installed add-ons, themes, Discord webhook)

Decided with the user on 2026-12-17. Basis for the next plan.

The add-on work is three projects, done in this order, each designed on its
own: **1. the foundation (this document)**, 2. styles (split the Windows 11
skin from the layout, then the 24 skins, Croquis and Rétro 95), 3. add-ons
that carry a program (first: AI upscaling of screenshots, Real-ESRGAN via
ONNX).

## Intent

Keep Captuwured light and simple for most people, and let anyone add what
they want on top: more colour themes, a Discord webhook destination, other
languages, later styles and tools. Only the user (Raidtech) publishes
add-ons for now. The code is public, so others may one day propose add-ons;
the user reviews each one before it enters the add-on repository. People who
make their own add-ons can install them by hand to test them, without the
store.

### Goals

- An **Add-ons** entry in the navigation column, at the foot, above
  Settings, with two sub-entries (like Library › Clips / Screenshots):
  - **Installed** (the default): every installed add-on with its type,
    version and origin; **Update** on each one with a newer version in the
    catalogue, **Update all (n)**, **Remove**, **Install from a file…**.
  - **Store**: tabs **Themes**, **Styles**, **Sharing**, **Tools**,
    **Languages**; a grid of tiles (preview image, name, type, Install /
    Installed ✓).
- A **badge with a number** on Add-ons when updates are waiting. Updates
  are **only announced**: the user clicks to install them. Nothing updates
  by itself.
- **Settings › Appearance**: the theme and the style are chosen from a
  **grid of thumbnails** (four per row), showing only what is built in or
  installed. One tile per theme family, light and dark side by side, with a
  Light / Dark switch under it; a theme that exists in one mode only says
  so ("Dark only"). The style grid shows "Windows 11" alone until project 2.
  No link to the store from here.
- **Hand install**: any add-on installed from a file shows a clear warning
  before it is installed, and carries a **"Not verified"** tag in
  Installed. It never updates from the catalogue. If it contains a
  program (project 3), the warning says so in plain words; it is still
  allowed after confirmation.
- First add-ons in the catalogue:
  - **themes** made from the kept palettes (`docs/design/palettes.json`,
    `docs/design/palettes-64.json`);
  - the **Discord webhook** sharing destination;
  - **language packs** (the existing pack format).
- **Developer documentation** in the add-on repository: the format, what
  each type may contain, how to install by hand to test, how to propose an
  add-on (pull request).

### Non-goals

- Styles (project 2) and add-ons with a program (project 3). The format
  reserves their types; the app refuses them with a clear message until
  then.
- Payments, licences, accounts, ratings, download counts: everything is
  free and anonymous.
- Automatic updates of add-ons.

### Anti-goals (a failure even if it works)

- Anything built in leaves the base app. The four built-in themes
  (Système Clair / Sombre, Captuwured Clair / Sombre), French, Fireshare,
  ShareX and catbox stay exactly as they are.
- An add-on from the store installed without its signature checked, or a
  catalogue that someone other than the user can publish.
- The app needing the internet for anything but browsing the store and
  downloading: installed add-ons work offline; no catalogue request at all
  until the user opens the Store or an update check runs (see below).
- A look that breaks Windows 11 Settings fidelity (see the project's
  Win 11 style rules: no white control outlines, no native select pop-ups).

## Constraints

- Nothing is pushed to GitHub until the user says so. Until then the app
  reads a **local catalogue** (a folder on disk) so everything can be tested
  end to end; the online address is a constant switched on later.
- New dependencies need the user's approval (listed below).
- The UI is English by default with French as an option: every new text
  goes through the i18n catalogues (`en.json` and French), and the French
  guard test stays green.
- Themes must work with the logo: the logo follows the theme (`--logo`,
  `--logo-arc`, `--logo-acc`), so a theme add-on carries those tokens too.

## Approaches considered

- **A. A second public GitHub repository, `captuwured-addons` (chosen).**
  One folder per add-on. A proposal is a pull request the user reviews.
  A script on the user's PC packs the add-ons, signs the catalogue with the
  user's key (which never leaves the PC) and uploads everything to a GitHub
  release; the app fetches the catalogue from a fixed address and checks
  the signature with the public key built into the app. Free hosting,
  nothing to maintain, and a stolen GitHub account cannot publish a fake
  add-on.
- B. The catalogue on the user's site (raidtech.xyz): full control and
  download counts, but a server to maintain and proposals handled by hand.
- C. Add-ons shipped inside each app release, the store only switching them
  on: rejected, it makes the installer heavier and needs an app release for
  every new theme.

## Decided

### The add-on file

- One file, **`<id>-<version>.cwaddon`**: a ZIP archive holding
  `addon.json` (the manifest), the add-on's files, and `preview.png` (the
  tile image, at most 512×320).
- `addon.json`: `id` (lower-case letters, digits and `-`, unique, e.g.
  `theme-sauge`), `name` (English) and optional `name_fr`, `type`
  (`theme`, `sharing`, `language`; `style` and `tool` reserved), `version`
  (semantic), `min_app` (the oldest app version it works with), `author`,
  `description` / `description_fr`, and per type:
  - **theme**: `modes` (`light`, `dark`, or both) and, per mode, the full
    set of colour tokens of `theme.css` (the same names: `--mica`, `--main`,
    `--card`, …, `--logo*`, `--ok*`, `--danger*`). A theme may only set
    colour tokens: no other CSS, no URLs, no fonts.
  - **sharing**: one `.sxcu` file (the ShareX format the app already
    reads).
  - **language**: one `<code>.json` file in the existing pack format.
- The app refuses an archive with anything unexpected: an unknown type, a
  file the type does not allow, a path with `..` or an absolute path, a
  token outside the allowed list, a value that is not a colour, a total
  size over a limit (proposed: 5 MB unpacked for these three types).

### Where add-ons live

- `%APPDATA%\Captuwured\addons\<id>\` holds the unpacked add-on and its
  `addon.json`; an `installed.json` next to them records each add-on's
  version and origin (`store` or `file`).
- A **language** add-on is also made visible to the existing pack reader
  (`%APPDATA%\Captuwured\languages`); a **sharing** add-on appears as an
  uploader beside the imported `.sxcu` ones. Removing the add-on removes
  them. A file the user put there by hand before is never touched.
- The chosen theme is stored as now in `[ui] theme`, which becomes an open
  id: the built-in ids stay, an add-on theme is `addon:<id>:<mode>`. If
  that add-on is removed or broken, the app falls back to the first-launch
  theme (Captuwured, light or dark like Windows) and says so once.
- An add-on theme must also show from the first frame: `theme-boot.js`
  keeps the tokens of the chosen add-on theme in `localStorage` next to the
  setting it already keeps.

### The catalogue

- `catalogue.json`: the list of add-ons (id, name, type, version, min_app,
  size, SHA-256 of the `.cwaddon`, download address, preview address),
  signed with **minisign** (`catalogue.json.minisig`). The app holds the
  user's public key.
- The app downloads the catalogue when the Store is opened, and checks for
  updates **once a day at most, at start**, the result showing as the badge.
  (My call: a setting "Check for add-on updates" in Settings, on by
  default; off means the Store is the only time the app goes online.)
- Every download is checked: the catalogue signature, then the archive's
  SHA-256 against the signed catalogue, then the archive's contents (as for
  a hand install). Any failure: nothing is installed, the reason is shown.
- An add-on whose `min_app` is newer than the app shows "Needs Captuwured
  x.y" instead of Install.

### The add-on repository (`captuwured-addons`)

- One folder per add-on (its `addon.json`, files and `preview.png`), a
  `README` with the developer documentation, and a publish script for the
  user's PC: validate every add-on (the same rules as the app), pack the
  `.cwaddon` files, write `catalogue.json`, sign it with the user's minisign
  key, upload to a GitHub release.
- The same validation is available to add-on developers (a command of
  `clipper-cli`, proposed `clipper-cli addon check <folder|file>`), so they
  can test before installing by hand.
- Until the user agrees to publish, the repository is a folder of this
  repo or next to it, and the app's catalogue address points to a local
  folder in debug builds.

### The Discord webhook add-on

- A **sharing** add-on whose `.sxcu` posts the file to a Discord webhook
  (multipart, field `file`, link `{json:attachments[0].url}`).
- The webhook address is a secret (its token is in the path). The current
  secret split only looks at field names in `Headers` / `Arguments`, so the
  builder must make sure the webhook address is kept in the Credential
  Manager, never in the saved file, and that the user is asked for it when
  the add-on is installed (or the first time it is used).
- The existing "Discord" destination (copy for Discord) stays as it is; the
  webhook appears as its own destination.

### Dependencies to approve

- `minisign-verify` (verify the catalogue signature; small, no
  dependencies).
- `minisign` (sign the catalogue; in `clipper-cli` only).
- A ZIP reader (`zip`, with only deflate) unless the builder finds one
  already in the dependency tree.
- `sha2` for the archive hash, unless already in the tree.
- `ureq` (already used) for downloads.

## Calls made after the builder check (mine, not the user's; the user may overrule)

- **Testing before publishing, in the installed build.** The catalogue
  address is read at run time: the built-in online address by default, and
  a local folder when `[addons] catalogue = "<folder>"` is set in
  `config.toml` (not shown in Settings). Same rule in debug and release,
  so the user can test the whole Store flow in the installed app before
  anything is on GitHub. Before publishing, with no override, the Store
  shows "The store is not available yet" when the address cannot be read.
- **OS icons with an add-on theme.** The tray, taskbar, window and
  shortcut icons are prebuilt bitmaps per built-in theme. An add-on theme
  uses the built-in mono mark of the same mode (black on light, white on
  dark, which is already the default logo). Only the logo drawn inside the
  app follows the add-on's `--logo*` tokens. No rasteriser dependency.
- **Tokens of a theme add-on.** A required core per mode: `--mica`,
  `--main`, `--card`, `--sub`, `--dialog`, `--tx`, `--mut`, `--dim`,
  `--acc`, `--on-acc`, `--logo`, `--logo-arc`, `--logo-acc`. Every other
  colour token of `theme.css` is optional and, when missing, taken from the
  built-in Système theme of the same mode. Shadows (`--shadow*`) and the
  icon, track and stage tokens (`--ic-*`, `--trk-*`, `--stage`,
  `--on-stage`) are never set by an add-on: always inherited. Values:
  `#RGB`, `#RRGGBB`, `#RRGGBBAA` or `rgba(r,g,b,a)` only. The app,
  `clipper-cli addon check` and the publish script share one validator
  (the Rust crate).
- **Signing key.** A throwaway development key pair is made now for the
  local catalogue and committed with its public half only in debug
  fixtures. The user's real key is created by the user, on their PC, with
  a password, when they decide to publish; its public half then replaces
  the one built into the app. Signing is a `clipper-cli addon publish`
  subcommand using the `minisign` crate (added to the dependencies to
  approve, in `clipper-cli` only: the app itself only verifies).
- **Language add-ons** only add a language: a language add-on for `en` or
  `fr` (or one that amends French) is refused. A pack the user put in
  `languages\` by hand wins over an add-on with the same code (the add-on
  shows "Hidden by languages\<code>.json"). Installing or removing one
  takes effect without restarting: the catalogues are reloaded.
- **Where the add-on repository lives until it is published.** A folder
  `addons/` in this repository (sources of the add-ons, the developer
  README, test catalogue), split into `captuwured-addons` when the user
  publishes.

## Left to the builder

- The exact Rust module layout (a new crate `clipper-addons` is the natural
  place for the format, validation and catalogue; the Tauri commands in the
  app), command names, and how the front is split into components.
- Download progress, cancel, and what the Store shows offline or when the
  catalogue cannot be read (a plain message and a Retry button).
- How the palettes become themes: which palettes have both modes, the
  derivation of the tokens that `palettes.json` does not give, and checking
  contrast like the built-in themes do.
- The thumbnails in Appearance are drawn from the theme tokens (a small app
  drawn in CSS, as in the mockup), not from images; the Store tiles use
  `preview.png`.
- Mockups: `.superpowers/brainstorm/boutique-1797517463/` (`addons-v2.html`
  for Add-ons / Store, `apparence-picker.html` variant A for Appearance).
