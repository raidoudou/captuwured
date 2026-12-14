"""Generate the 24 logo concepts of Raidtech Clipper (docs/design/logos/svg/).

Every mark is drawn on a 256 grid, black first. Accent parts carry class="a"
(filled) or class="s" (stroked) so the board can colour them; standalone,
they stay black.
"""
from pathlib import Path

INK = "#111111"
OUT = Path(__file__).parent / "svg"

C = {}  # id -> (name, family, idea, body)


def add(i, name, family, idea, body):
    C[i] = (name, family, idea, body)


# ---- Famille 1 : le tampon ----------------------------------------------
add(1, "Anneau tampon", "Le tampon",
    "Le tampon circulaire dont on détache le dernier segment : le clip.",
    f'''<g fill="none" stroke="{INK}" stroke-width="28">
<path transform="translate(-8 0)" d="M204.13 163.5A84 84 0 1 1 204.13 92.5"/>
<path class="s" transform="translate(-8 0)" d="M226.33 103.44A84 84 0 0 1 226.33 152.56"/>
</g>''')

add(2, "Retour", "Le tampon",
    "Une boucle qui revient en arrière autour du point d'enregistrement.",
    f'''<g transform="translate(0 -6)">
<path fill="none" stroke="{INK}" stroke-width="26" d="M206.78 141.89A80 80 0 1 0 148.71 205.27"/>
<path fill="{INK}" d="M181.55 196.46L154.03 232.84L139.53 178.74Z"/>
<circle class="a" fill="{INK}" cx="128" cy="128" r="28"/>
</g>''')

add(3, "Sablier", "Le tampon",
    "Le haut du sablier se vide sans cesse ; le bas garde ce qui compte.",
    f'''<path fill="{INK}" d="M66 28H190A10 10 0 0 1 200 38V40A10 10 0 0 1 190 50H66A10 10 0 0 1 56 40V38A10 10 0 0 1 66 28Z M66 206H190A10 10 0 0 1 200 216V218A10 10 0 0 1 190 228H66A10 10 0 0 1 56 218V216A10 10 0 0 1 66 206Z"/>
<path fill="none" stroke="{INK}" stroke-width="14" stroke-linejoin="round" d="M80 66H176L128 120Z"/>
<path class="a" fill="{INK}" d="M128 136L184 192H72Z"/>''')

add(4, "Pile de clips", "Le tampon",
    "Les clips s'empilent derrière celui qu'on rejoue.",
    f'''<g fill="none" stroke="{INK}" stroke-width="12" stroke-linecap="round">
<path d="M46 164V74A18 18 0 0 1 64 56H184"/>
<path d="M68 186V96A18 18 0 0 1 86 78H206"/>
</g>
<path class="a" fill="{INK}" fill-rule="evenodd" d="M106 100H206A18 18 0 0 1 224 118V192A18 18 0 0 1 206 210H106A18 18 0 0 1 88 192V118A18 18 0 0 1 106 100Z M142 132V178L181.84 155Z"/>''')

# ---- Famille 2 : la coupe -----------------------------------------------
add(5, "Crochets", "La coupe",
    "Deux crochets de sélection autour d'un instant.",
    f'''<path fill="{INK}" d="M52 44H104V72H80V184H104V212H52Z M204 44H152V72H176V184H152V212H204Z"/>
<circle class="a" fill="{INK}" cx="128" cy="128" r="26"/>''')

add(6, "Coupe en biais", "La coupe",
    "La ligne de temps, coupée net : le morceau gardé se soulève.",
    f'''<g transform="translate(0 10)">
<path fill="{INK}" d="M64 96H172L135.05 160H64A32 32 0 0 1 64 96Z"/>
<path class="a" fill="{INK}" transform="translate(10 -20)" d="M190 96H192A32 32 0 0 1 192 160H153.05Z"/>
</g>''')

add(7, "Trombone", "La coupe",
    "Un trombone (le clip) plié en bouton lecture.",
    f'''<path fill="none" stroke="{INK}" stroke-width="18" stroke-linecap="round" stroke-linejoin="round" transform="translate(0 4)" d="M48 196V37L206 128L84 198.4V99.4L134 128"/>''')

add(8, "Poignées", "La coupe",
    "Les poignées de rognage de l'éditeur, qui encadrent la lecture.",
    f'''<path fill="{INK}" fill-rule="evenodd" d="M48 52H60A12 12 0 0 1 72 64V192A12 12 0 0 1 60 204H48A12 12 0 0 1 36 192V64A12 12 0 0 1 48 52Z M196 52H208A12 12 0 0 1 220 64V192A12 12 0 0 1 208 204H196A12 12 0 0 1 184 192V64A12 12 0 0 1 196 52Z M72 76H184V88H72Z M72 168H184V180H72Z"/>
<path class="a" fill="{INK}" d="M113 104V152L154.57 128Z"/>''')

# ---- Famille 3 : les lettres --------------------------------------------
add(9, "C lecture", "Les lettres",
    "Le C de Clipper s'ouvre sur un bouton lecture.",
    f'''<path fill="none" stroke="{INK}" stroke-width="32" d="M192.35 182A84 84 0 1 1 192.35 74"/>
<path class="a" fill="{INK}" d="M108 84V172L220 128Z"/>''')

add(10, "R lecture", "Les lettres",
    "Le R de Raidtech, dont l'œil est un bouton lecture.",
    f'''<path fill="{INK}" fill-rule="evenodd" d="M56 40H140A58 58 0 0 1 140 156L200 216H150L92 158V216H56Z M100 72V124L145.03 98Z"/>''')

import math


def _seg(a0, a1, r=84, cx=128, cy=128):
    p = lambda a: (cx + r * math.cos(math.radians(a)), cy + r * math.sin(math.radians(a)))
    (x0, y0), (x1, y1) = p(a0), p(a1)
    return f"M{x0:.2f} {y0:.2f}A{r} {r} 0 0 1 {x1:.2f} {y1:.2f}"


_segs = [(45 + 30 * k + 4, 45 + 30 * k + 26) for k in range(9)]
add(11, "C secondes", "Les lettres",
    "Un C fait de secondes ; les deux dernières, celles qu'on garde, s'allument.",
    f'''<g fill="none" stroke="{INK}" stroke-width="32" transform="translate(6 0)">
<path d="{''.join(_seg(a, b) for a, b in _segs[:7])}"/>
<path class="s" d="{''.join(_seg(a, b) for a, b in _segs[7:])}"/>
</g>''')

_px = [(0, 0, 4), (0, 3, 4), (0, 1, 1), (0, 2, 1), (0, 4, 1), (0, 5, 1), (0, 6, 1),
       (4, 1, 1), (4, 2, 1), (2, 4, 1), (3, 5, 1)]
_rects = "".join(f"M{58 + 28 * c} {30 + 28 * r}h{28 * w}v28h{-28 * w}Z" for c, r, w in _px)
add(12, "R pixel", "Les lettres",
    "Un R en pixels de jeu ; le dernier pixel, celui de la jambe, est le clip.",
    f'''<path fill="{INK}" d="{_rects}"/>
<path class="a" fill="{INK}" d="M170 198h28v28h-28Z"/>''')

# ---- Famille 4 : la capture ---------------------------------------------
CORNERS = ("M40 40H96V64H64V96H40Z M216 40V96H192V64H160V40Z "
           "M216 216H160V192H192V160H216Z M40 216V160H64V192H96V216Z")
add(13, "Viseur rec", "La capture",
    "Le cadre de capture et le voyant d'enregistrement, rien d'autre.",
    f'''<path fill="{INK}" d="{CORNERS}"/>
<circle class="a" fill="{INK}" cx="128" cy="128" r="36"/>''')

add(14, "Viseur éclair", "La capture",
    "Le cadre de capture traversé par l'instant : un éclair.",
    f'''<path fill="{INK}" d="{CORNERS}"/>
<path class="a" fill="{INK}" d="M146 52H176L150 110H180L110 204L128.76 134H98.66Z"/>''')

add(15, "Marque-page", "La capture",
    "Un signet : on marque le moment pour le revoir.",
    f'''<path fill="{INK}" fill-rule="evenodd" d="M88 32H168A16 16 0 0 1 184 48V224L128 184L72 224V48A16 16 0 0 1 88 32Z M114 76V132L162.5 104Z"/>''')

add(16, "Fenêtre rec", "La capture",
    "La fenêtre du jeu, capturée sans y toucher.",
    f'''<path fill="{INK}" fill-rule="evenodd" d="M52 48H204A20 20 0 0 1 224 68V188A20 20 0 0 1 204 208H52A20 20 0 0 1 32 188V68A20 20 0 0 1 52 48Z M48 84V192H208V84Z"/>
<circle class="a" fill="{INK}" cx="128" cy="138" r="28"/>''')

# ---- Famille 5 : l'instant ----------------------------------------------
add(17, "Chrono", "L'instant",
    "Un chronomètre dont seules les dernières secondes sont remplies.",
    f'''<circle fill="none" stroke="{INK}" stroke-width="22" cx="128" cy="140" r="80"/>
<path fill="{INK}" d="M110 22H146A4 4 0 0 1 150 26V40A4 4 0 0 1 146 44H110A4 4 0 0 1 106 40V26A4 4 0 0 1 110 22Z M120 44H136V56H120Z"/>
<path class="a" fill="{INK}" d="M128 140L128 84A56 56 0 0 1 176.5 112Z"/>''')

_bars = [(28, 56), (54, 104), (80, 72), (106, 136)]
_abars = [(156, 152), (182, 88)]
_b = "".join(f'<rect x="{x}" y="{128 - h / 2}" width="16" height="{h}" rx="8"/>' for x, h in _bars)
_a = "".join(f'<rect class="a" x="{x}" y="{128 - h / 2}" width="16" height="{h}" rx="8"/>' for x, h in _abars)
add(18, "Onde", "L'instant",
    "Le son du jeu défile ; les crochets gardent les dernières secondes.",
    f'''<g transform="translate(5 0)" fill="{INK}">{_b}{_a}</g>
<path transform="translate(5 0)" fill="none" stroke="{INK}" stroke-width="12" d="M156 40H140V216H156 M198 40H214V216H198"/>''')

add(19, "Rembobiner", "L'instant",
    "Le double chevron de retour, pris dans une pastille d'application.",
    f'''<path class="a" fill="{INK}" fill-rule="evenodd" d="M76 32H180A44 44 0 0 1 224 76V180A44 44 0 0 1 180 224H76A44 44 0 0 1 32 180V76A44 44 0 0 1 76 32Z M63 128L121 84V172Z M135 128L193 84V172Z"/>''')

add(20, "Touche", "L'instant",
    "La touche du raccourci : un appui, un clip.",
    f'''<path fill="{INK}" fill-rule="evenodd" d="M68 44H188A28 28 0 0 1 216 72V184A28 28 0 0 1 188 212H68A28 28 0 0 1 40 184V72A28 28 0 0 1 68 44Z M76 62A16 16 0 0 0 60 78V156A16 16 0 0 0 76 172H180A16 16 0 0 0 196 156V78A16 16 0 0 0 180 62Z"/>
<circle class="a" fill="{INK}" cx="128" cy="117" r="30"/>''')

# ---- Famille 6 : l'emblème ----------------------------------------------
add(21, "Blason", "L'emblème",
    "Le blason d'un raid, frappé d'un bouton lecture.",
    f'''<path fill="{INK}" fill-rule="evenodd" d="M128 26L212 54V122C212 174 178 208 128 230C78 208 44 174 44 122V54Z M108 88V160L170.35 124Z"/>''')

add(22, "Comète", "L'emblème",
    "Le point rec file : l'instant qu'on vient de vivre laisse une traîne.",
    f'''<g transform="translate(10 0)">
<g fill="none" stroke="{INK}" stroke-width="16" stroke-linecap="round">
<path d="M64 98H108 M28 128H108 M64 158H108"/>
</g>
<circle class="a" fill="{INK}" cx="166" cy="128" r="42"/>
</g>''')

add(23, "Réticule", "L'emblème",
    "Le réticule du joueur ; il lui manque un quart, celui qu'on a gardé.",
    f'''<g fill="none" stroke="{INK}" stroke-width="20">
<path d="M208 128A80 80 0 1 1 128 48"/>
<path stroke-linecap="round" d="M128 30V66 M128 190V226 M30 128H66 M190 128H226"/>
</g>
<circle class="a" fill="{INK}" cx="128" cy="128" r="16"/>''')

add(24, "Losange", "L'emblème",
    "Une gemme taillée : le meilleur moment, mis de côté.",
    f'''<path fill="{INK}" fill-rule="evenodd" d="M128 20L236 128L128 236L20 128Z M106 94V162L164.89 128Z"/>''')


def main():
    OUT.mkdir(exist_ok=True)
    for i, (name, fam, idea, body) in C.items():
        svg = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">\n'
               f'<title>{i:02d} {name}</title>\n{body}\n</svg>\n')
        (OUT / f"{i:02d}.svg").write_text(svg, encoding="utf-8")
    print(f"{len(C)} SVG in {OUT}")


if __name__ == "__main__":
    main()
