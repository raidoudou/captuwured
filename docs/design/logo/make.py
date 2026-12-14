"""Default logo of Raidtech Clipper: 003 Anneau tranché, one colour.

The mark follows the theme: logo.svg / logo-small.svg are drawn in
currentColor, so the app paints them with the theme's accent
(color: var(--acc)). The fixed files use the default accent of
app/src/lib/theme.css (#005FB8 light, #60CDFF dark).

The small cut drops the thin inner arc, which vanishes under ~48 px: it is
the one used for the app icon (16 px tray, taskbar) and the title bars.
Running this script also writes the icon source of the app,
app/src-tauri/icons/source.svg; then, from app/:
npm run tauri icon src-tauri/icons/source.svg
"""
import re
import sys
from pathlib import Path

HERE = Path(__file__).parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(HERE.parent / "logos"))

from gen2 import F, G, ann  # noqa: E402

ACC_LIGHT, ACC_DARK = "#005FB8", "#60CDFF"


def body(colour, detail=True):
    """The two halves of the ring (and, at large sizes, the inner arc)."""
    parts = [F("x", ann(124, 134, 58, 92, 120, 300))]
    if detail:
        parts.append(F("x", ann(124, 134, 40, 48, 140, 280)))
    parts.append(G((9, -16), F("x", ann(124, 134, 58, 92, -60, 120))))
    return re.sub(r'data-c="x"', f'fill="{colour}"', "".join(parts))


def svg(inner, title, bg=None, size=256):
    rect = f'<rect width="256" height="256" rx="56" fill="{bg}"/>\n' if bg else ""
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="{size}" height="{size}">\n'
            f"<title>{title}</title>\n{rect}{inner}\n</svg>\n")


def main():
    icon = svg(f'<g transform="translate(128 128) scale(.7) translate(-128 -128)">{body("#FFFFFF", False)}</g>',
               "Raidtech Clipper", bg=ACC_LIGHT, size=1024)
    files = {
        HERE / "logo.svg": svg(body("currentColor"), "Raidtech Clipper (couleur du thème)"),
        HERE / "logo-small.svg": svg(body("currentColor", False), "Raidtech Clipper, petite taille (couleur du thème)"),
        HERE / "logo-light.svg": svg(body(ACC_LIGHT), "Raidtech Clipper, accent clair"),
        HERE / "logo-dark.svg": svg(body(ACC_DARK), "Raidtech Clipper, accent sombre"),
        HERE / "app-icon.svg": icon,
        ROOT / "app" / "src-tauri" / "icons" / "source.svg": icon,
    }
    for path, text in files.items():
        path.write_text(text, encoding="utf-8")
    print("\n".join(str(p.relative_to(ROOT)) for p in files))


if __name__ == "__main__":
    main()
