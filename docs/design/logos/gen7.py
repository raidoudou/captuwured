"""Round 7: the current logo (003 Anneau tranché) crossed with CaptUwUred.

Writes one SVG per concept in svg7/ and the board index7.html.
Run: python docs/design/logos/gen7.py
"""
from html import escape

import gen6
from gen2 import HERE, ann, pol
from gen6 import INK, PAP, ACC, U, om, zig, st, face, text, circ

SUP = "var(--sup,#9AA0A8)"
TACC = "var(--tacc,#E5322D)"


def P(d, col):
    return f'<path d="{d}" fill="{col}"/>'


def logo(inner=True):
    """003 as drawn in gen4: main half, thin inner arc, accent half lifted."""
    return (P(ann(124, 134, 58, 92, 120, 300), INK)
            + (P(ann(124, 134, 40, 48, 140, 280), SUP) if inner else "")
            + f'<g transform="translate(9 -16)">{P(ann(124, 134, 58, 92, -60, 120), ACC)}</g>')


def place(body, x, y, k):
    return f'<g transform="translate({x} {y}) scale({k}) translate(-128 -128)">{body}</g>'


def ear(a0, a1, tip, col, dx=0, dy=0):
    p = [pol(124, 134, 88, a0), pol(124, 134, 124, tip), pol(124, 134, 88, a1)]
    d = "M" + "L".join(f"{x + dx:.1f} {y + dy:.1f}" for x, y in p) + "Z"
    return f'<path d="{d}" fill="{col}" stroke="{col}" stroke-width="10" stroke-linejoin="round"/>'


EARS = ear(208, 240, 226, INK) + ear(302, 334, 316, ACC, 9, -16)
FACE = face(124, 130, 0.62, 9, INK, ACC)


def two_u(tilt=0):
    red = f'<g transform="translate(190 82) rotate({tilt})">{P(ann(0, 0, 32, 50, 0, 180), ACC)}</g>'
    return P(ann(70, 96, 32, 50, 0, 180), INK) + red + st(om(128, 168, 60), SUP, 12)


def lid():
    return (P(ann(124, 148, 58, 92, 0, 180), INK)
            + f'<g transform="translate(0 -20)">{P(ann(124, 148, 58, 92, 180, 360), ACC)}</g>'
            + st(om(124, 146, 60), SUP, 12))


def uwu_glyph(y=80, h=96, sw=18):
    return (st(U(44, y, 56, h), INK, sw, "butt") + st(zig(128, y + 24, 64, h - 24), SUP, sw)
            + f'<g transform="translate(0 -12)">{st(U(212, y, 56, h), ACC, sw, "butt")}</g>')


def glasses():
    return place(logo(False), 78, 104, 0.42) + place(logo(False), 180, 104, 0.42) + st(om(128, 176, 64), SUP, 12)


def small_c(cx, cy):
    return (P(ann(cx, cy, 10, 18, 120, 300), INK)
            + f'<g transform="translate(2 -3.5)">{P(ann(cx, cy, 10, 18, -60, 20), ACC)}</g>')


def tile(body, k=0.74):
    body = body.replace(INK, "#FFFFFF").replace(PAP, "#111111").replace(SUP, "#8A8F96").replace(ACC, TACC)
    return ('<rect x="10" y="10" width="236" height="236" rx="54" fill="#111111" stroke="#3A3A3A" stroke-width="4"/>'
            + place(body, 128, 128, k))


NAME = f'Capt<tspan fill="{ACC}">UwU</tspan>red'

FAMS = {
    "Petites touches": "Le 003 reste entier ; on lui ajoute juste de quoi sourire. Le moins de changement possible.",
    "Les moitiés deviennent des U": "Une moitié d'anneau, c'est un U. Les deux moitiés du 003 deviennent les deux U de UwU.",
    "Avec le nom": "Le logo à côté du nom CaptUwUred, ou fondu dans ses lettres.",
    "Icônes d'app": "Les pistes les plus fortes en tuile « Mono inversé » (marque blanche sur #111), celle de l'exe et de l'installeur.",
}

C = {
    1: ("ω au centre", "Petites touches",
        "Le petit arc gris intérieur devient une bouche de chat ω. Seul changement.",
        logo(False) + st(om(124, 128, 60), SUP, 12)),
    2: ("Visage dedans", "Petites touches",
        "Le visage UwU loge dans l'anneau, à la place de l'arc gris.",
        logo(False) + FACE),
    3: ("Oreilles", "Petites touches",
        "Deux oreilles de chat sur l'anneau, une noire, une rouge qui suit la moitié soulevée.",
        EARS + logo()),
    4: ("Oreilles et visage", "Petites touches",
        "Les oreilles plus le visage : l'anneau devient une tête de chat.",
        EARS + logo(False) + FACE),
    5: ("Sourire", "Petites touches",
        "L'arc gris descend en sourire sous deux yeux U fermés.",
        logo(False) + st(U(100, 104, 18, 22) + U(148, 104, 18, 22), INK, 10)
        + P(ann(124, 134, 36, 44, 30, 150), SUP)),
    6: ("Bouton rec", "Petites touches",
        "Un bouton rec rouge au cœur de l'anneau, qui sourit en ω.",
        logo(False) + circ(124, 132, 36, ACC) + st(om(124, 124, 40), PAP, 9)),
    7: ("Deux U", "Les moitiés deviennent des U",
        "La moitié noire et la moitié rouge, tournées vers le haut : deux yeux fermés. La rouge reste soulevée.",
        two_u()),
    8: ("Clin d'œil", "Les moitiés deviennent des U",
        "Comme Deux U, mais la moitié rouge penche : la coupe en biais du 003 devient un clin d'œil.",
        two_u(-18)),
    9: ("Couvercle", "Les moitiés deviennent des U",
        "L'anneau tranché à l'horizontale : un U noir et un couvercle rouge qui se referme sur le ω. Capturé.",
        lid()),
    10: ("UwU tracé", "Les moitiés deviennent des U",
         "UwU écrit au trait de l'anneau : U noir, w gris, U rouge soulevé comme la moitié du 003.",
         uwu_glyph()),
    11: ("CU", "Les moitiés deviennent des U",
         "La moitié noire fait le C, la rouge fait le U qui sort de sa bouche : les initiales.",
         P(ann(118, 128, 58, 92, 90, 270), INK) + P(ann(150, 112, 24, 46, 0, 180), ACC)
         + P(ann(118, 128, 38, 46, 120, 240), SUP)),
    12: ("Lunettes", "Les moitiés deviennent des U",
         "Deux petits 003 en guise d'yeux, et le ω dessous.",
         glasses()),
    13: ("Côte à côte", "Avec le nom",
         "Le 003 tel quel, suivi du nom. UwU en rouge, comme l'accent du logo.",
         place(logo(), 40, 128, 0.32)
         + text(162, 140, 31, NAME, extra=' textLength="168" lengthAdjust="spacingAndGlyphs"')),
    14: ("Empilé", "Avec le nom",
         "Le 003 au-dessus du nom, pour l'écran d'accueil et le site.",
         place(logo(), 128, 94, 0.62)
         + text(128, 220, 40, NAME, extra=' textLength="224" lengthAdjust="spacingAndGlyphs"')),
    15: ("Le C", "Avec le nom",
         "Le 003 en miniature prend la place du C de Capt.",
         small_c(30, 128)
         + f'<text x="52" y="144" font-family="{gen6.FONT}" font-size="44" font-weight="700" fill="{INK}" '
         f'textLength="196" lengthAdjust="spacingAndGlyphs">apt<tspan fill="{ACC}">UwU</tspan>red</text>'),
    16: ("Visage et nom", "Avec le nom",
         "L'anneau au visage UwU au-dessus du nom.",
         place(logo(False) + FACE, 128, 94, 0.62)
         + text(128, 220, 40, NAME, extra=' textLength="224" lengthAdjust="spacingAndGlyphs"')),
    17: ("Deux U et nom", "Avec le nom",
         "Les deux moitiés en yeux, « captured » écrit dessous.",
         place(two_u(), 128, 100, 0.7)
         + f'<text x="128" y="222" text-anchor="middle" font-family="{gen6.FONT}" font-size="40" font-weight="700" fill="{INK}">captured</text>'),
    18: ("Capt / UwU / red", "Avec le nom",
         "Le nom sur trois lignes, UwU tracé au trait de l'anneau au milieu.",
         text(128, 70, 46, "Capt") + place(uwu_glyph(), 128, 132, 0.62) + text(128, 236, 46, "red")),
    19: ("Tuile visage", "Icônes d'app",
         "Le n° 2 en tuile Mono inversé.",
         tile(logo(False) + FACE)),
    20: ("Tuile deux U", "Icônes d'app",
         "Le n° 7 en tuile.",
         tile(two_u(), 0.8)),
    21: ("Tuile ω", "Icônes d'app",
         "Le n° 1 en tuile : le plus proche de l'icône actuelle.",
         tile(logo(False) + st(om(124, 128, 60), SUP, 12))),
    22: ("Tuile chat", "Icônes d'app",
         "Le n° 4 en tuile, oreilles comprises.",
         tile(EARS + logo(False) + FACE, 0.66)),
    23: ("Tuile couvercle", "Icônes d'app",
         "Le n° 9 en tuile.",
         tile(lid())),
    24: ("Tuile lunettes", "Icônes d'app",
         "Le n° 12 en tuile.",
         tile(glasses(), 0.82)),
}


def mark(i, cls="m"):
    return f'<svg class="{cls}" viewBox="0 0 256 256" aria-hidden="true">{C[i][3]}</svg>'


def card(i):
    name, _, idea, _ = C[i]
    sizes = "".join(f'<span class="sz" style="--s:{s}px">{mark(i, f"t{s}")}<em>{s}</em></span>' for s in (48, 32, 16))
    return (f'<article class="c" id="logo-{i:02d}"><div class="st">{mark(i)}</div>'
            f'<h3><b>{i:02d}</b> {escape(name)}</h3><p>{escape(idea)}</p><div class="sizes">{sizes}</div></article>')


def svg_file(body):
    for k, v in ((INK, "#111111"), (PAP, "#FFFFFF"), (ACC, "#E5322D"), (SUP, "#9AA0A8"), (TACC, "#E5322D")):
        body = body.replace(k, v)
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">{body}</svg>\n'


INTRO = ("Le logo actuel, le 003 Anneau tranché, croisé avec le nouveau nom. Une moitié d'anneau ressemble déjà à un U : "
         "c'est le pont entre les deux. Quatre pistes de six : de petites touches sur le 003, ses moitiés en U, "
         "le logo avec le nom, et les meilleures en icône d'app. Couleurs de la palette Rec (noir, gris, rouge) ; "
         "« Noir seul » montre la version mono par défaut de l'app.")


def main():
    out = HERE / "svg7"
    out.mkdir(exist_ok=True)
    for i, v in C.items():
        (out / f"{i:02d}.svg").write_text(svg_file(v[3]), encoding="utf-8")
    sections = "".join(
        f'<section class="band"><div class="in"><h2>{escape(fam)}</h2><p class="fd">{escape(desc)}</p><div class="grid">'
        + "".join(card(i) for i, v in C.items() if v[1] == fam) + "</div></div></section>"
        for fam, desc in FAMS.items())
    tray = "".join(f'<a href="#logo-{i:02d}" title="{i:02d} {escape(v[0])}">{mark(i, "ti")}</a>' for i, v in C.items())
    ref = f'<svg viewBox="0 0 256 256" aria-hidden="true" style="width:1em;height:1em;vertical-align:-.12em">{logo()}</svg>'
    html = (gen6.TEMPLATE
            .replace("<title>Planche de logos CaptUwUred</title>", "<title>Logo 003 × CaptUwUred</title>")
            .replace("Capt<span>UwU</span>red · 24 logos", f"{ref} 003 × Capt<span>UwU</span>red")
            .replace(gen6.TEMPLATE.split("<p>Le nom marie")[1].split("</p>")[0], "")
            .replace("<p>Le nom marie</p>", f"<p>{escape(INTRO)}</p>")
            .replace("--pap:var(--card)}", "--pap:var(--card);--sup:light-dark(#9aa0a8,#6b7079);--tacc:var(--acc)}")
            .replace(":root[data-mono]{--acc:var(--ink)}",
                     ":root[data-mono]{--acc:var(--ink);--sup:color-mix(in srgb,var(--ink) 40%,transparent);--tacc:#fff}")
            .replace("gen6.py dessine les 24 marques (svg6/NN.svg", "gen7.py dessine les 24 marques (svg7/NN.svg, gris #9AA0A8")
            .replace(".grid{display:grid;grid-template-columns:repeat(4,", ".grid{display:grid;grid-template-columns:repeat(3,")
            .replace("%SECTIONS%", sections).replace("%TRAY%", tray))
    (HERE / "index7.html").write_text(html, encoding="utf-8")
    print("svg7/ and index7.html written")


if __name__ == "__main__":
    main()
