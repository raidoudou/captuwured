"""Default logo of Raidtech Clipper: 003 Anneau tranché, one colour.

The mark follows the theme: logo.svg is drawn in currentColor, so the app
paints it with the theme's accent (color: var(--acc)). The fixed files use
the default accent of app/src/lib/theme.css (#005FB8 light, #60CDFF dark).

Running this script (python docs/design/logo/make.py, with Pillow) also
makes every icon of the app:
- app/src-tauri/icons/source.svg, the mark alone filling the square, and
  the icons Tauri draws from it (npm run tauri icon);
- app/src-tauri/icons/sized/{light,dark}/<px>.png, the mark at each small
  size (notification area, title bars, taskbar) in the ink of a light or a
  dark taskbar: the app switches them with the theme of Windows. Windows
  shrinks a 256 px image badly, so the app hands it the one drawn at the
  size it shows. Up to 32 px the mark is fitted to the pixel grid (see
  `fitted`);
- icon.ico rebuilt with the static icon of the .exe and of the installer
  (white mark on a dark outlined tile) drawn at each size; the tile is for
  them only, the app gives its windows and tray the bare mark;
- app/public/favicon.ico, the bare mark.

The PNGs are rasterised here, not by a browser: each pixel gets the exact
share of the mark it covers (polygons drawn 64 times larger, then averaged).
"""
import shutil
import subprocess
from math import cos, radians, sin
from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).parent
ROOT = HERE.parents[2]
APP = ROOT / "app"
ICONS = APP / "src-tauri" / "icons"
SIZES = (16, 20, 24, 32, 40, 48, 64)
FITTED = 32  # up to this size, the icon is fitted to its pixel grid
SUPERSAMPLE = 64

ACC_LIGHT, ACC_DARK = "#005FB8", "#60CDFF"
# The logo is one colour, the ink of the theme (--logo of theme.css): dark
# on light surfaces, white on dark ones.
INK_LIGHT, INK_DARK = "#1B1B1B", "#FFFFFF"
# The icon of the .exe (Start menu, Explorer, installer) cannot follow the
# theme: the white mark on a dark rounded tile with a grey outline ("Mono
# inversé" of palettes-64.json), readable on light and dark.
TILE_BG, TILE_LINE, TILE_INK = "#111111", "#3A3A3A", "#FFFFFF"
TILE_RADIUS = 0.09  # corner radius, share of the side
TILE_MARK = 0.62    # width of the mark, share of the side

# A sector: centre, inner and outer radius, from and to angle (degrees,
# clockwise), and the shift of the piece.
MARK = [
    (124, 134, 58, 92, 120, 300, 0, 0),    # left half of the ring
    (124, 134, 40, 48, 140, 280, 0, 0),    # inner arc
    (124, 134, 58, 92, -60, 120, 9, -16),  # right half, slid along the cut
]
# The square the icon shows of the 256 grid: the ring spans x 32-225,
# y 26-230, this box keeps a margin of ~4 %.
ICON_BOX = (24, 22, 208)


def fitted(px):
    """The mark fitted to a grid of px × px pixels, and its box.

    Same drawing, but the widths are whole pixels, at least 1 (the inner arc,
    the gap to it), and the centre sits on a pixel corner, so the edges fall
    on pixels instead of blurring across them. The right half still slides
    along the cut (direction 300°), by at least 1.5 px so the step shows.
    """
    r = round(px * 0.45)
    ring = max(2, int(r * 0.37 + 0.4))
    gap = max(1, round(r * 0.11))
    arc = max(1, round(r * 0.087))
    r_in, a_out = r - ring, r - ring - gap
    a_in = a_out - arc
    d = max(1.5, 0.2 * r)
    dx, dy = d * 0.5, -d * 0.866
    cx, cy = round(px / 2 - dx / 2), round(px / 2 - dy / 2)
    return [
        (cx, cy, r_in, r, 120, 300, 0, 0),
        (cx, cy, a_in, a_out, 140, 280, 0, 0),
        (cx, cy, r_in, r, -60, 120, dx, dy),
    ], (0, 0, px)


def small(px):
    """The sectors and box of the icon at px: fitted up to FITTED."""
    return fitted(px) if px <= FITTED else (MARK, ICON_BOX)


def n(v):
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s == "-0" else s


def pol(cx, cy, r, a):
    return cx + r * cos(radians(a)), cy + r * sin(radians(a))


def path(sector):
    cx, cy, r0, r1, a0, a1, dx, dy = sector
    cx, cy = cx + dx, cy + dy
    lg = 1 if (a1 - a0) % 360 > 180 else 0
    p = [pol(cx, cy, r, a) for r, a in ((r1, a0), (r1, a1), (r0, a1), (r0, a0))]
    return (f"M{n(p[0][0])} {n(p[0][1])}A{r1} {r1} 0 {lg} 1 {n(p[1][0])} {n(p[1][1])}"
            f"L{n(p[2][0])} {n(p[2][1])}A{r0} {r0} 0 {lg} 0 {n(p[3][0])} {n(p[3][1])}Z")


def svg(sectors, colour, title, size=256, box=(0, 0, 256)):
    x, y, w = box
    paths = "".join(f'<path fill="{colour}" d="{path(s)}"/>' for s in sectors)
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{n(x)} {n(y)} {n(w)} {n(w)}" '
            f'width="{size}" height="{size}">\n<title>{title}</title>\n{paths}\n</svg>\n')


def title_svg(ink, accent, title, mark=None):
    """logo-title: the mark followed by the name, « UwU » in the accent.

    Lockup n°13 of docs/design/logos/gen7.py. 100 units high: the mark's box
    (ICON_BOX) fills the height, the name (Segoe UI Variable Display bold,
    the app's display font) has a cap height of ~0.39 of the ring and starts
    after a gap of ~0.17 of it. `mark`: the colours of the three pieces
    (left half, inner arc, right half) for a palette; by default all `ink`,
    like the app's logo.
    """
    x0, y0, w = ICON_BOX
    k = 100 / w
    paths = "".join(f'<path fill="{c}" d="{path(s)}"/>' for s, c in zip(MARK, mark or (ink,) * 3))
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 428 100" width="428" height="100">\n'
            f"<title>{title}</title>\n"
            f'<g transform="scale({k:.6f}) translate({-x0} {-y0})">{paths}</g>\n'
            '<text x="114" y="70" font-family="Segoe UI Variable Display, Segoe UI, sans-serif" '
            f'font-size="54" font-weight="700" fill="{ink}" textLength="310" lengthAdjust="spacingAndGlyphs">'
            f'Capt<tspan fill="{accent}">UwU</tspan>red</text>\n</svg>\n')


def mark_mask(sectors, box, side, offset, canvas):
    """A mask of canvas × canvas (supersampled) pixels with the sectors drawn:
    the square box of the drawing mapped onto a square of `side` pixels at
    (offset, offset)."""
    x0, y0, w = box
    k = side / w
    mask = Image.new("L", (canvas, canvas), 0)
    draw = ImageDraw.Draw(mask)
    for cx, cy, r0, r1, a0, a1, dx, dy in sectors:
        span = (a1 - a0) % 360 or 360
        steps = max(8, int(span * 2))
        outer = [pol(cx + dx, cy + dy, r1, a0 + span * i / steps) for i in range(steps + 1)]
        inner = [pol(cx + dx, cy + dy, r0, a0 + span * i / steps) for i in reversed(range(steps + 1))]
        draw.polygon([((x - x0) * k + offset, (y - y0) * k + offset) for x, y in outer + inner], fill=255)
    return mask


def raster(sectors, box, px, colour):
    """The sectors, seen through the square box, as a px × px RGBA image."""
    big = px * SUPERSAMPLE
    alpha = mark_mask(sectors, box, big, 0, big).resize((px, px), Image.Resampling.BOX)
    image = Image.new("RGBA", (px, px), colour)
    image.putalpha(alpha)
    return image


def tile_geometry(px):
    """Corner radius and outline of the tile, the mark (sectors, box), its
    side and its offset, in pixels of a px × px icon. Up to FITTED the mark
    is fitted to the pixel grid, on whole-pixel margins."""
    radius = max(2, round(px * TILE_RADIUS))
    line = max(1, round(px / 128))
    if px <= FITTED:
        inset = 2 if px <= 20 else round(px * (1 - TILE_MARK) / 2)
        side = px - 2 * inset
        sectors, box = fitted(side)
        return radius, line, sectors, box, side, inset
    side = px * TILE_MARK
    return radius, line, MARK, ICON_BOX, side, (px - side) / 2


def tile(px):
    """The static icon: the white mark on the dark outlined tile."""
    ss = SUPERSAMPLE
    big = px * ss
    radius, line, sectors, box, side, offset = tile_geometry(px)
    image = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((0, 0, big - 1, big - 1), radius * ss, fill=TILE_LINE)
    draw.rounded_rectangle((line * ss, line * ss, big - 1 - line * ss, big - 1 - line * ss),
                           (radius - line) * ss, fill=TILE_BG)
    image.paste(TILE_INK, mask=mark_mask(sectors, box, side * ss, offset * ss, big))
    return image.convert("RGBa").resize((px, px), Image.Resampling.BOX).convert("RGBA")


def tile_svg():
    """The static icon as an SVG of 256 (source of the icons of Tauri)."""
    radius, line, sectors, box, side, offset = tile_geometry(256)
    x0, y0, w = box
    k = side / w
    paths = "".join(f'<path fill="{TILE_INK}" d="{path(s)}"/>' for s in sectors)
    half = line / 2
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="1024" height="1024">\n'
            "<title>Raidtech Clipper</title>\n"
            f'<rect x="{n(half)}" y="{n(half)}" width="{n(256 - line)}" height="{n(256 - line)}" '
            f'rx="{n(radius - half)}" fill="{TILE_BG}" stroke="{TILE_LINE}" stroke-width="{line}"/>\n'
            f'<g transform="translate({n(offset)} {n(offset)}) scale({k:.6f}) translate({n(-x0)} {n(-y0)})">'
            f"{paths}</g>\n</svg>\n")


def title_files():
    return {
        # The base themes: Mono (light) and Mono inversé (dark), « UwU »
        # included; a palette gives title_svg its three colours instead.
        HERE / "logo-title.svg": title_svg("currentColor", "currentColor", "CaptUwUred (couleur du thème)"),
        HERE / "logo-title-light.svg": title_svg(INK_LIGHT, INK_LIGHT, "CaptUwUred, Mono (thème clair)"),
        HERE / "logo-title-dark.svg": title_svg(INK_DARK, INK_DARK, "CaptUwUred, Mono inversé (thème sombre)"),
    }


def main():
    icon = tile_svg()
    files = {
        HERE / "logo.svg": svg(MARK, "currentColor", "Raidtech Clipper (couleur du thème)"),
        HERE / "logo-light.svg": svg(MARK, INK_LIGHT, "Raidtech Clipper, thème clair"),
        HERE / "logo-dark.svg": svg(MARK, INK_DARK, "Raidtech Clipper, thème sombre"),
        HERE / "app-icon.svg": icon,
        ICONS / "source.svg": icon,
        **title_files(),
    }
    for file, text in files.items():
        file.write_text(text, encoding="utf-8")

    # The icons of Tauri (Windows only: drop the mobile sets it adds).
    subprocess.run("npm run tauri icon src-tauri/icons/source.svg", cwd=APP, shell=True,
                   check=True, capture_output=True)
    for mobile in ("android", "ios"):
        shutil.rmtree(ICONS / mobile, ignore_errors=True)

    # The icons the app sets itself (notification area, windows), in the ink
    # of the taskbar's theme: sized/light/ for a light taskbar, sized/dark/.
    sized = ICONS / "sized"
    for stale in sized.glob("*.png"):
        stale.unlink()
    for theme, ink in (("light", INK_LIGHT), ("dark", INK_DARK)):
        (sized / theme).mkdir(parents=True, exist_ok=True)
        for px in SIZES:
            out = sized / theme / f"{px}.png"
            raster(*small(px), px, ink).save(out, optimize=True)
            files[out] = ""
    # The .exe, Start menu, Explorer and installer take their icon from
    # icon.ico: rebuild it with the tile drawn at each size, up to 256 px.
    images = [tile(px) for px in SIZES]
    tile(256).save(ICONS / "icon.ico", sizes=[(s, s) for s in (*SIZES, 256)], append_images=images)
    files[ICONS / "icon.ico"] = ""
    # The pages' favicon: the bare mark, like every icon but the .exe's.
    marks = [raster(*small(px), px, INK_LIGHT) for px in (16, 32, 48)]
    marks[-1].save(APP / "public" / "favicon.ico", sizes=[(16, 16), (32, 32), (48, 48)], append_images=marks[:-1])
    print("\n".join(str(p.relative_to(ROOT)) for p in files))


if __name__ == "__main__":
    main()
