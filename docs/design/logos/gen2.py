"""Round 2: 24 richer marks, six around each kept direction (01, 06, 20, 22).

Marks use three tones and the ground: data-c="p" (main), "q" (support),
"r" (accent), "k" (knock-out, ground colour). Stroked parts use data-s.
Standalone files are written for every palette in svg2/<palette>/NN.svg.
"""
import json
from math import cos, sin, radians
from pathlib import Path

HERE = Path(__file__).parent

# The palettes live in docs/design/palettes.json (also meant for app themes).
PALETTES = {
    p["id"]: (p["name"], p["ground"], p["main"], p["support"], p["accent"])
    for p in json.loads((HERE.parent / "palettes.json").read_text(encoding="utf-8"))["palettes"]
}


def n(v):
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s == "-0" else s


def pol(cx, cy, r, a):
    return cx + r * cos(radians(a)), cy + r * sin(radians(a))


def pt(p):
    return f"{n(p[0])} {n(p[1])}"


def ann(cx, cy, r0, r1, a0, a1):
    """Annular sector, clockwise from a0 to a1 (degrees)."""
    lg = 1 if (a1 - a0) % 360 > 180 else 0
    return (f"M{pt(pol(cx, cy, r1, a0))}A{r1} {r1} 0 {lg} 1 {pt(pol(cx, cy, r1, a1))}"
            f"L{pt(pol(cx, cy, r0, a1))}A{r0} {r0} 0 {lg} 0 {pt(pol(cx, cy, r0, a0))}Z")


def rr(x, y, w, h, r):
    return (f"M{n(x + r)} {n(y)}H{n(x + w - r)}A{r} {r} 0 0 1 {n(x + w)} {n(y + r)}V{n(y + h - r)}"
            f"A{r} {r} 0 0 1 {n(x + w - r)} {n(y + h)}H{n(x + r)}A{r} {r} 0 0 1 {n(x)} {n(y + h - r)}"
            f"V{n(y + r)}A{r} {r} 0 0 1 {n(x + r)} {n(y)}Z")


def ci(cx, cy, r):
    return f"M{n(cx - r)} {n(cy)}a{r} {r} 0 1 0 {n(2 * r)} 0a{r} {r} 0 1 0 {n(-2 * r)} 0Z"


def play(x, cy, h):
    """Equilateral play triangle: vertical base at x, height h."""
    return f"M{n(x)} {n(cy - h / 2)}V{n(cy + h / 2)}L{n(x + 0.866 * h)} {n(cy)}Z"


def poly(*ps):
    return "M" + "L".join(pt(p) for p in ps) + "Z"


def F(c, d, extra=""):
    return f'<path data-c="{c}"{extra} d="{d}"/>'


def S(c, d, w, extra=""):
    return f'<path data-s="{c}" fill="none" stroke-width="{w}"{extra} d="{d}"/>'


def G(t, *items):
    return f'<g transform="translate({t[0]} {t[1]})">' + "".join(items) + "</g>"


EO = ' fill-rule="evenodd"'
RC = ' stroke-linecap="round"'
RJ = ' stroke-linecap="round" stroke-linejoin="round"'

M = {}  # id -> (name, base, idea, body)


def add(i, name, base, idea, *items):
    M[i] = (name, base, idea, "".join(items))


# ---- Autour de 01 : l'anneau tampon --------------------------------------
B1 = "01 Anneau tampon"
add(1, "Tampon segmenté", B1,
    "Douze secondes en anneau ; les plus récentes foncent, la dernière s'en va.",
    G((-8, 0),
      *[F("q" if k <= 7 else "p", ann(128, 128, 66, 98, 30 * k - 12, 30 * k + 12)) for k in range(1, 12)],
      G((16, 0), F("r", ann(128, 128, 66, 98, -12, 12))),
      F("p", play(115.3, 128, 44))))

add(2, "Double anneau", B1,
    "Un anneau de tampon, un anneau de lecture, et le clip qui se détache.",
    G((-9, 0),
      F("p", ann(128, 128, 78, 100, 20, 340)),
      F("q", ci(128, 128, 62) + ci(128, 128, 50), EO),
      G((18, 0), F("r", ann(128, 128, 78, 100, -14, 14))),
      F("r", ci(128, 128, 24))))

add(3, "Cadran", B1,
    "L'anneau devient un cadran gradué : le tampon se compte en secondes.",
    G((-8, 0),
      F("p", ann(128, 128, 72, 98, 25, 335)),
      *[S("q", f"M{pt(pol(128, 128, 44 if a % 90 == 0 else 52, a))}L{pt(pol(128, 128, 60, a))}", 6, RC)
        for a in range(0, 360, 15)],
      G((16, 0), F("r", ann(128, 128, 72, 98, -17, 17))),
      F("p", ci(128, 128, 12))))

add(4, "Ruban", B1,
    "L'anneau en ruban à deux faces, plié autour du moment gardé.",
    G((-8, 0),
      F("p", ann(128, 128, 66, 98, 180, 338)),
      F("q", ann(128, 128, 66, 98, 22, 177)),
      F("q", ann(128, 128, 50, 58, 200, 320)),
      G((16, 0), F("r", ann(128, 128, 66, 98, -16, 16))),
      F("r", ci(128, 128, 20))))

add(5, "Anneau écran", B1,
    "Le tampon tourne autour de l'écran du jeu ; le clip en sort.",
    G((-9, 0),
      F("p", ann(128, 128, 82, 102, 30, 330)),
      F("q", rr(78, 94, 100, 68, 12)),
      F("k", play(114, 128, 36)),
      G((18, 0), F("r", ann(128, 128, 82, 102, -22, 22)))))

_dots = [(a, 5 + 9 * (a - 35) / 290) for a in range(35, 326, 24)]
add(6, "Anneau de points", B1,
    "Un indicateur de chargement qui ne s'arrête jamais : le tampon, point par point.",
    *[F("r" if i == len(_dots) - 1 else ("p" if i >= len(_dots) - 5 else "q"), ci(*pol(128, 128, 86, a), r))
      for i, (a, r) in enumerate(_dots)],
    F("p", play(113, 128, 50)))

# ---- Autour de 06 : la coupe en biais ------------------------------------
B6 = "06 Coupe en biais"


def cutbar(y0, h, x0, x1, ct, gap, lift, cl, cr):
    """Bar from x0 to x1 (rounded ends), cut at 60° with top at ct."""
    r = h / 2
    dx = 0.577 * h
    left = f"M{n(x0 + r)} {n(y0)}H{n(ct)}L{n(ct - dx)} {n(y0 + h)}H{n(x0 + r)}A{n(r)} {n(r)} 0 0 1 {n(x0 + r)} {n(y0)}Z"
    right = (f"M{n(ct + gap)} {n(y0)}H{n(x1 - r)}A{n(r)} {n(r)} 0 0 1 {n(x1 - r)} {n(y0 + h)}"
             f"H{n(ct + gap - dx)}Z")
    return F(cl, left) + G(lift, F(cr, right))


add(7, "Pistes", B6,
    "Les trois pistes de l'éditeur, tranchées d'un seul geste.",
    cutbar(64, 32, 36, 220, 150, 12, (8, -8), "p", "r"),
    cutbar(112, 32, 36, 220, 150, 12, (8, -8), "q", "r"),
    cutbar(160, 32, 36, 220, 150, 12, (8, -8), "q", "r"))

add(8, "Tête de lecture", B6,
    "La ligne de temps coupée là où passe la tête de lecture.",
    cutbar(110, 48, 28, 228, 150, 16, (6, -12), "p", "q"),
    S("r", "M138 64V200", 8, RC),
    F("r", "M124 44H152L138 68.25Z"))

_lf = (40, 120)
add(9, "Bloc tranché", B6,
    "La ligne de temps en volume : la tranche fraîche brille.",
    G((-8, 10),
      F("p", rr(40, 120, 110, 48, 0)),
      F("q", poly((40, 120), (150, 120), (174, 96), (64, 96))),
      F("r", poly((150, 120), (174, 96), (174, 144), (150, 168))),
      G((14, -30),
        F("r", rr(164, 120, 36, 48, 0)),
        F("q", poly((164, 120), (200, 120), (224, 96), (188, 96))),
        F("p", poly((200, 120), (224, 96), (224, 144), (200, 168))))))

add(10, "Pastille coupée", B6,
    "La coupe en biais, prête à devenir l'icône de l'app.",
    F("p", rr(32, 32, 192, 192, 44)),
    cutbar(106, 44, 58, 198, 146, 14, (6, -12), "k", "R"))

_wave = [40, 72, 108, 60, 132, 84, 116, 64, 96]
add(11, "Onde coupée", B6,
    "Le son du jeu défile ; on en coupe la fin et on la garde.",
    *[F("p" if i < 6 else "r", rr(34 + 22 * i + (6 if i >= 6 else 0), 118 - h / 2 - (12 if i >= 6 else 0), 12, h, 6))
      for i, h in enumerate(_wave)],
    cutbar(196, 14, 34, 228, 166, 10, (6, -4), "q", "r"))

add(12, "Règle de temps", B6,
    "Sous la règle des secondes, le morceau coupé se soulève.",
    *[S("q", f"M{40 + 16 * i} {100 - (20 if i % 4 == 0 else 10)}V100", 4, RC) for i in range(12)],
    cutbar(118, 44, 32, 224, 160, 14, (6, -14), "p", "r"))

# ---- Autour de 20 : la touche --------------------------------------------
B20 = "20 Touche"
add(13, "Touche en relief", B20,
    "La touche du raccourci en volume : le dessus, la jupe, le voyant.",
    F("q", rr(40, 56, 176, 160, 30)),
    F("p", rr(56, 40, 144, 136, 22)),
    F("R", ci(128, 106, 30)),
    F("k", ci(117, 96, 7)))

add(14, "Combinaison", B20,
    "Deux touches pressées ensemble : Alt, puis F10.",
    F("q", rr(28, 28, 124, 124, 24)),
    F("k", rr(80, 76, 156, 156, 32)),
    F("p", rr(88, 84, 140, 140, 26) + rr(104, 98, 108, 96, 14), EO),
    F("r", ci(158, 146, 24)))

add(15, "Appui", B20,
    "Un appui sur la touche, et l'onde part : le clip est pris.",
    F("p", rr(64, 104, 128, 120, 22) + rr(78, 116, 100, 78, 12), EO),
    F("r", ci(128, 155, 20)),
    S("q", f"M{pt(pol(128, 155, 64, 220))}A64 64 0 0 1 {pt(pol(128, 155, 64, 320))}", 12, RC),
    S("r", f"M{pt(pol(128, 155, 92, 225))}A92 92 0 0 1 {pt(pol(128, 155, 92, 315))}", 12, RC))

add(16, "Touche écran", B20,
    "Le dessus de la touche est un écran : appuyer, c'est rejouer.",
    F("p", rr(40, 44, 176, 168, 28) + rr(60, 62, 136, 110, 16), EO),
    F("q", rr(72, 74, 112, 86, 8)),
    F("r", play(116.5, 117, 40)))

add(17, "Bouton rec", B20,
    "La touche porte un vrai bouton d'enregistrement, cerclé.",
    F("p", rr(40, 44, 176, 168, 28) + rr(60, 62, 136, 110, 16), EO),
    F("q", ci(128, 117, 42) + ci(128, 117, 33), EO),
    F("r", ci(128, 117, 24)))

add(18, "Pavé", B20,
    "Un coin de clavier ; une seule touche compte.",
    *[F("q", rr(x, y, 84, 84, 18) + rr(x + 10, y + 8, 64, 58, 10), EO)
      for x, y in ((40, 40), (132, 40), (40, 132))],
    F("p", rr(132, 132, 84, 84, 18)),
    F("R", ci(174, 168, 18)))

# ---- Autour de 22 : la comète --------------------------------------------
B22 = "22 Comète"
add(19, "Traînées", B22,
    "Le point rec file, sa traîne en deux tons.",
    G((4, 0),
      S("q", "M70 88H112 M84 168H112", 14, RC),
      S("p", "M24 112H108 M40 144H108", 14, RC),
      F("r", ci(170, 128, 44))))

_orb = [(-70, 15), (-95, 12), (-120, 9.5), (-145, 7.5), (-170, 5.5)]
add(20, "Orbite", B22,
    "Le point fait le tour du tampon et laisse des traces de plus en plus petites.",
    S("q", ci(128, 128, 84), 6),
    *[F("p", ci(*pol(128, 128, 84, a), r)) for a, r in _orb],
    F("r", ci(*pol(128, 128, 84, -40), 24)),
    F("p", ci(128, 128, 22)))

CORN = ("M40 40H96V64H64V96H40Z M216 40V96H192V64H160V40Z "
        "M216 216H160V192H192V160H216Z M40 216V160H64V192H96V216Z")
add(21, "Comète cadrée", B22,
    "Le cadre de capture attrape la comète au vol.",
    F("q", CORN),
    S("p", "M92 108H110 M72 128H110 M92 148H110", 12, RC),
    F("r", ci(148, 128, 30)))

add(22, "Chevrons", B22,
    "Deux chevrons de vitesse poussent le point rec.",
    S("q", "M54 88L82 128L54 168", 20, RJ),
    S("p", "M102 88L130 128L102 168", 20, RJ),
    F("r", ci(180, 128, 40)))

_head = [(c, r) for c in range(8, 14) for r in range(5, 11) if (c, r) not in ((8, 5), (13, 5), (8, 10), (13, 10))]
_cells = {"r": _head, "p": [(6, r) for r in range(6, 10)], "q": [(4, 7), (4, 8), (2, 7), (2, 8)]}
add(23, "Comète pixel", B22,
    "La comète en pixels de jeu ; la traîne s'effrite.",
    *[F(c, "".join(f"M{16 * x} {16 * y}h16v16h-16Z" for x, y in cells)) for c, cells in _cells.items()])

add(24, "Comète facettée", B22,
    "Une comète brillante : un cône de lumière et deux éclats.",
    F("q", poly((36, 128), (168, 84), (168, 172))),
    F("p", poly((60, 94), (150, 86), (150, 100))),
    F("p", poly((60, 162), (150, 156), (150, 170))),
    F("r", ci(166, 128, 46)),
    F("k", ci(150, 110, 10)))


def paint(body, pal):
    _, bg, p, q, r = PALETTES[pal][:5]
    col = {"p": p, "q": q, "r": r, "k": bg, "R": bg if pal == "mono" else r}
    for c, v in col.items():
        body = body.replace(f'data-c="{c}"', f'fill="{v}"').replace(f'data-s="{c}"', f'stroke="{v}"')
    return body


def main():
    for pal in PALETTES:
        d = HERE / "svg2" / pal
        d.mkdir(parents=True, exist_ok=True)
        bg = PALETTES[pal][1]
        for i, (name, _, _, body) in M.items():
            (d / f"{i:02d}.svg").write_text(
                f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">\n<title>{i:02d} {name}</title>\n'
                f'<rect width="256" height="256" fill="{bg}"/>\n{paint(body, pal)}\n</svg>\n', encoding="utf-8")
    print(f"{len(M)} marks x {len(PALETTES)} palettes")


if __name__ == "__main__":
    main()
