"""Round 4: 96 proposals mixing the kept marks 01 Anneau (A), 06 Coupe (B),
20 Touche (C) and 22 Comète (D).

48 compositions (6 per pair, 2 per triple, 4 with all four), each in two
versions: plain, and inside an app tile. Every composition takes three
roles (m main, s support, a accent) so the tile version can remap them.
Same palettes and conventions as gen2.py. Files: svg4/<palette>/NNN.svg.
"""
from math import cos, sin, radians

from gen2 import HERE, PALETTES, F, S, G, EO, RC, ann, rr, ci, poly, pol, pt, n, paint

COMBOS = {"AB": "Anneau + Coupe", "AC": "Anneau + Touche", "AD": "Anneau + Comète",
          "BC": "Coupe + Touche", "BD": "Coupe + Comète", "CD": "Touche + Comète",
          "ABC": "Anneau + Coupe + Touche", "ABD": "Anneau + Coupe + Comète",
          "ACD": "Anneau + Touche + Comète", "BCD": "Coupe + Touche + Comète", "ABCD": "Les quatre"}


# ---- Building blocks ------------------------------------------------------
def T(x, y):
    return (n(x), n(y))


def ring(cx, cy, R, w, m, a=None, gc=0, gap=50, seg=None, det=None):
    r0, r1 = R - w / 2, R + w / 2
    if not gap:
        return F(m, ci(cx, cy, r1) + ci(cx, cy, r0), EO)
    out = F(m, ann(cx, cy, r0, r1, gc + gap / 2, gc + 360 - gap / 2))
    if a:
        seg = seg or gap * 0.68
        det = w * 0.6 if det is None else det
        out += G(T(det * cos(radians(gc)), det * sin(radians(gc))),
                 F(a, ann(cx, cy, r0, r1, gc - seg / 2, gc + seg / 2)))
    return out


def key(x, y, w, h, m, hole=True):
    rad = min(w, h) * 0.165
    b, top, bot = w * 0.114, h * 0.107, h * 0.238
    fx, fy, fw, fh = x + b, y + top, w - 2 * b, h - top - bot
    d = rr(x, y, w, h, rad) + (rr(fx, fy, fw, fh, rad * 0.57) if hole else "")
    return F(m, d, EO)


def face(x, y, w, h):
    """Centre of a key's face."""
    top, bot = h * 0.107, h * 0.238
    return x + w / 2, y + top + (h - top - bot) / 2


def comet(cx, cy, r, m, a, ang=0, mid=1.9, side=1.05):
    sw, e, off = 0.38 * r, cx - r - 0.38 * r, 0.71 * r
    lines = (f"M{n(e - side * r)} {n(cy - off)}H{n(e)} M{n(e - mid * r)} {n(cy)}H{n(e)} "
             f"M{n(e - side * r)} {n(cy + off)}H{n(e)}")
    body = S(m, lines, n(sw), RC) + F(a, ci(cx, cy, r))
    return f'<g transform="rotate({ang} {n(cx)} {n(cy)})">{body}</g>' if ang else body


def lcut(x0, y, h, ct, m):
    r, dx = h / 2, 0.577 * h
    return F(m, f"M{n(x0 + r)} {n(y)}H{n(ct)}L{n(ct - dx)} {n(y + h)}H{n(x0 + r)}A{n(r)} {n(r)} 0 0 1 {n(x0 + r)} {n(y)}Z")


def rcut(ct, x1, y, h, m, lift=(0, 0)):
    r, dx = h / 2, 0.577 * h
    return G(T(*lift), F(m, f"M{n(ct)} {n(y)}H{n(x1 - r)}A{n(r)} {n(r)} 0 0 1 {n(x1 - r)} {n(y + h)}H{n(ct - dx)}Z"))


def cut(x0, x1, y, h, ct, m, a, gap=None, lift=None):
    gap = 0.28 * h if gap is None else gap
    lift = lift or (0.16 * h, -0.31 * h)
    return lcut(x0, y, h, ct, m) + rcut(ct + gap, x1, y, h, a, lift)


def trails(e, cy, off, lens, m, w=14):
    return S(m, " ".join(f"M{n(e - L)} {n(cy + o)}H{n(e)}" for o, L in zip(off, lens)), w, RC)


def wrap(body):
    return f'<g transform="translate({n(body[0])} {n(body[1])})">{body[2]}</g>' if isinstance(body, tuple) else body


# ---- Compositions -----------------------------------------------------------
C = []  # (combo, name, idea, fn(m, s, a))


def comp(combo, name, idea):
    def deco(fn):
        C.append((combo, name, idea, fn))
        return fn
    return deco


# AB : anneau + coupe
@comp("AB", "Ligne traversante", "La ligne de temps sort du tampon par sa brèche et s'y fait couper.")
def _(m, s, a):
    return ring(100, 128, 72, 24, m, gap=64) + cut(52, 232, 112, 32, 196, s, a)


@comp("AB", "Anneau tranché", "Le tampon coupé net en biais ; la moitié gardée se soulève.")
def _(m, s, a):
    return (F(m, ann(124, 134, 58, 92, 120, 300)) + F(s, ann(124, 134, 40, 48, 140, 280))
            + G((9, -16), F(a, ann(124, 134, 58, 92, -60, 120))))


@comp("AB", "Clef", "L'anneau et la barre forment une clef ; son bout coupé ouvre le clip.")
def _(m, s, a):
    return ring(76, 128, 50, 20, m, gap=40) + lcut(112, 116, 24, 196, m) + rcut(203, 236, 116, 24, a, (4, -8)) + F(s, ci(76, 128, 14))


@comp("AB", "Coupe au cœur", "Une coupe au centre du tampon, qui perd son dernier segment.")
def _(m, s, a):
    return ring(128, 128, 96, 20, s, a, gap=50) + cut(60, 196, 108, 40, 142, m, a)


@comp("AB", "Jauge", "Le tampon en jauge au-dessus de la ligne coupée.")
def _(m, s, a):
    return G((0, 4), F(m, ann(128, 150, 72, 100, 180, 330)),
             G(T(*[12 * v for v in (cos(radians(345)), sin(radians(345)))]), F(a, ann(128, 150, 72, 100, 334, 356))),
             cut(28, 228, 166, 32, 150, s, a))


@comp("AB", "Écrou", "L'anneau du tampon, et le morceau coupé posé dans sa brèche.")
def _(m, s, a):
    return (ring(120, 128, 84, 28, m, gap=56) + F(s, ci(120, 128, 22))
            + G((10, 0), F(a, poly((198, 96), (222, 110), (222, 160), (198, 146)))))


# AC : anneau + touche
@comp("AC", "Touche tampon", "Le voyant de la touche devient le tampon qui tourne.")
def _(m, s, a):
    return key(40, 44, 176, 168, m) + ring(128, 117, 30, 12, s, a, gap=60, det=8)


@comp("AC", "Touche cerclée", "La touche au centre du tampon ; un appui, un segment s'en va.")
def _(m, s, a):
    fx, fy = face(80, 78, 96, 94)
    return ring(128, 128, 100, 16, m, a, gap=44) + key(80, 78, 96, 94, s) + F(a, ci(fx, fy, 14))


@comp("AC", "Touche segmentée", "Les secondes du tampon en couronne sur la touche.")
def _(m, s, a):
    segs = "".join(F("a" if k == 7 else "s", ann(128, 117, 24, 38, 45 * k - 85, 45 * k - 50)) for k in range(8))
    return key(40, 44, 176, 168, m) + segs.replace('data-c="a"', f'data-c="{a}"').replace('data-c="s"', f'data-c="{s}"')


@comp("AC", "Anneau à touche", "Le segment détaché du tampon est une petite touche.")
def _(m, s, a):
    return ring(104, 128, 76, 26, m, gap=64) + F(s, ci(104, 128, 20)) + key(176, 100, 56, 56, a)


@comp("AC", "Touche ronde", "Une touche ronde ; sur sa face, le tampon.")
def _(m, s, a):
    return F(m, ci(128, 128, 100) + ci(128, 116, 72), EO) + ring(128, 116, 40, 14, s, a, gap=56, det=8)


@comp("AC", "Touche losange", "La touche tournée d'un quart, le tampon sur la face.")
def _(m, s, a):
    fx, fy = face(56, 56, 144, 144)
    return (f'<g transform="rotate(45 128 128)">' + key(56, 56, 144, 144, m)
            + ring(fx, fy, 24, 10, s, a, gap=60, gc=-45, det=6) + "</g>")


# AD : anneau + comète
@comp("AD", "Sortie du tampon", "Le point rec file hors du tampon par sa brèche.")
def _(m, s, a):
    return ring(108, 128, 80, 24, m, gap=64) + comet(194, 128, 26, s, a)


@comp("AD", "Orbite", "La comète fait le tour du tampon.")
def _(m, s, a):
    return (ring(128, 128, 84, 10, s, gap=0) + F(m, ann(128, 128, 76, 92, -120, -66))
            + F(m, ann(128, 128, 79, 89, -150, -128)) + F(m, ann(128, 128, 81, 87, -170, -158))
            + F(a, ci(*pol(128, 128, 84, -45), 22)) + F(m, ci(128, 128, 18)))


@comp("AD", "Comète annulaire", "La tête de la comète est le tampon lui-même.")
def _(m, s, a):
    return G((-4, 0), ring(170, 128, 36, 16, m, a, gap=56, det=8),
             trails(118, 128, (-24, 0, 24), (38, 76, 38), s))


@comp("AD", "Comète intérieure", "Dans le tampon, le moment file vers la sortie.")
def _(m, s, a):
    return ring(128, 128, 96, 18, m, a, gap=50) + comet(150, 128, 22, s, a)


@comp("AD", "Traînées circulaires", "Les traînées de la comète suivent la courbe du tampon.")
def _(m, s, a):
    return ('<g transform="translate(128 128) scale(1.25) translate(-112 -84)">' + F(m, ann(128, 128, 66, 80, -170, -62)) + F(s, ann(128, 128, 40, 50, -150, -66))
             + F(s, ann(128, 128, 94, 102, -140, -66)) + F(a, ci(*pol(128, 128, 73, -45), 20)) + "</g>")


@comp("AD", "Tampon filant", "Le tampon entier file, et lâche son segment devant lui.")
def _(m, s, a):
    return ring(148, 128, 64, 22, m, a, gap=50) + trails(58, 128, (-30, 0, 30), (30, 48, 30), s)


# BC : coupe + touche
@comp("BC", "Barre sur touche", "La ligne de temps coupée, sur la face de la touche.")
def _(m, s, a):
    return key(40, 44, 176, 168, m) + cut(72, 184, 101, 32, 144, s, a)


@comp("BC", "Touche biseautée", "La touche coupée en biais ; le coin gardé se soulève.")
def _(m, s, a):
    return (F(m, "M68 44H160L216 141V184A28 28 0 0 1 188 212H68A28 28 0 0 1 40 184V72A28 28 0 0 1 68 44Z"
                 "M76 62H150L196 141.7V156A16 16 0 0 1 180 172H76A16 16 0 0 1 60 156V78A16 16 0 0 1 76 62Z", EO)
            + G((8, -10), F(a, "M173.9 44H188A28 28 0 0 1 216 72V116.9Z")) + F(s, ci(112, 117, 22)))


@comp("BC", "Barre d'espace", "La plus longue touche du clavier porte la ligne de temps.")
def _(m, s, a):
    return key(24, 80, 208, 100, m) + cut(56, 200, 111.5, 24, 146, s, a)


@comp("BC", "Touche et ligne", "Un appui au-dessus, la coupe en dessous.")
def _(m, s, a):
    fx, fy = face(64, 28, 128, 124)
    return key(64, 28, 128, 124, m) + F(a, ci(fx, fy, 22)) + cut(36, 220, 184, 32, 150, s, a)


@comp("BC", "Touche sur la ligne", "La touche posée sur la ligne de temps, juste avant la coupe.")
def _(m, s, a):
    fx, fy = face(52, 44, 96, 92)
    return cut(24, 232, 150, 44, 158, s, a) + key(52, 44, 96, 92, m) + F(a, ci(fx, fy, 15))


@comp("BC", "Touche fendue", "Une fente en biais traverse la touche ; le voyant est du bon côté.")
def _(m, s, a):
    return key(40, 44, 176, 168, m) + S("p" if m == "k" else "k", "M181 36L75 220", 12) + F(a, ci(166, 117, 16)) + F(s, ci(96, 117, 10))


# BD : coupe + comète
@comp("BD", "Traînée coupée", "La traînée centrale de la comète est une ligne de temps coupée.")
def _(m, s, a):
    return (F(a, ci(184, 128, 36)) + trails(134, 128, (-26, 26), (50, 50), s)
            + lcut(28, 121, 14, 100, m) + rcut(104, 140, 121, 14, a, (2, -4)))


@comp("BD", "Barre en point", "Le morceau coupé de la ligne devient le point rec.")
def _(m, s, a):
    return lcut(28, 104, 48, 140, m) + F(a, ci(192, 108, 30)) + trails(140, 168, (0,), (60,), s, 12)


@comp("BD", "Comète sur la ligne", "La comète file au-dessus de la ligne coupée.")
def _(m, s, a):
    return cut(32, 224, 172, 32, 150, s, a) + comet(176, 96, 26, m, a)


@comp("BD", "Traînées en biais", "Les traînées sont taillées en biais, comme la coupe.")
def _(m, s, a):
    def tr(y, x0, x1, h, c):
        d = 0.577 * h
        return F(c, poly((x0 + d, y - h / 2), (x1 + d, y - h / 2), (x1, y + h / 2), (x0, y + h / 2)))
    return tr(96, 96, 132, 16, s) + tr(128, 40, 132, 18, m) + tr(160, 96, 132, 16, s) + F(a, ci(184, 128, 38))


@comp("BD", "Coupe filante", "Le morceau gardé s'envole, avec sa traînée.")
def _(m, s, a):
    return cut(24, 200, 112, 40, 140, m, a, lift=(16, -20)) + trails(156, 84, (0, 16), (40, 24), s, 8)


@comp("BD", "Point tranché", "Le point rec lui-même est coupé en biais.")
def _(m, s, a):
    c = (176, 128)
    p1, p2 = pol(*c, 40, 120), pol(*c, 40, 300)
    return (F(m, f"M{pt(p1)}A40 40 0 0 1 {pt(p2)}Z") + G((6, -8), F(a, f"M{pt(p2)}A40 40 0 0 1 {pt(p1)}Z"))
            + trails(121, 128, (-28, 0, 28), (42, 76, 42), s, 15))


# CD : touche + comète
@comp("CD", "Touche filante", "La touche file : un appui, et c'est parti.")
def _(m, s, a):
    fx, fy = face(96, 56, 136, 136)
    return key(96, 56, 136, 136, m) + F(a, ci(fx, fy, 22)) + trails(80, 124, (-32, 0, 32), (36, 60, 36), s)


@comp("CD", "Comète sur touche", "Sur la face de la touche, la comète.")
def _(m, s, a):
    return key(40, 44, 176, 168, m) + comet(156, 117, 20, s, a)


@comp("CD", "Le point s'échappe", "Le voyant quitte la touche en flèche.")
def _(m, s, a):
    return key(36, 84, 148, 140, m) + comet(200, 58, 22, s, a, ang=-40)


@comp("CD", "Touche-comète", "Une touche en tête de comète.")
def _(m, s, a):
    fx, fy = face(124, 72, 104, 104)
    return key(124, 72, 104, 104, m) + F(a, ci(fx, fy, 16)) + trails(108, 124, (-24, 0, 24), (48, 80, 48), s)


@comp("CD", "Clavier filant", "Les touches s'alignent en traînée derrière la dernière.")
def _(m, s, a):
    fx, fy = face(136, 76, 104, 104)
    return G((-6, 0), F(s, rr(20, 112, 36, 36, 8)), F(s, rr(68, 100, 56, 56, 11)),
             key(136, 76, 104, 104, m), F(a, ci(fx, fy, 16)))


@comp("CD", "Touche ronde filante", "Une touche ronde qui file, voyant allumé.")
def _(m, s, a):
    return (F(m, ci(170, 128, 52) + ci(170, 120, 36), EO) + F(a, ci(170, 120, 18))
            + trails(108, 128, (-30, 0, 30), (48, 80, 48), s))


# Trios
@comp("ABC", "Touche tampon coupée", "Sur la touche, le tampon ; son segment est un morceau coupé.")
def _(m, s, a):
    return (key(40, 44, 176, 168, m) + ring(124, 117, 30, 12, s, gap=64)
            + G((6, -6), F(a, poly((160, 104), (178, 104), (170, 130), (152, 130)))))


@comp("ABC", "Emblème coupé", "Le tampon autour, la touche dedans, la coupe sur sa face.")
def _(m, s, a):
    fx, fy = face(68, 68, 120, 116)
    return ring(128, 128, 104, 14, m, a, gap=40) + key(68, 68, 120, 116, s) + cut(86, 170, fy - 12, 24, 136, m, a)


@comp("ABD", "Traînées du tampon", "Dans le tampon, une traînée coupée ; dehors, le point.")
def _(m, s, a):
    return (ring(104, 128, 80, 24, m, gap=64) + trails(160, 128, (-22, 22), (56, 56), s, 12)
            + lcut(64, 121, 14, 150, s) + F(a, ci(206, 120, 24)))


@comp("ABD", "Ligne en point", "La ligne traverse le tampon et devient le point rec.")
def _(m, s, a):
    return ring(116, 128, 84, 20, s, gap=60) + lcut(56, 112, 32, 172, m) + F(a, ci(206, 114, 24))


@comp("ACD", "Touche en orbite", "La touche au centre ; la comète sort du tampon.")
def _(m, s, a):
    fx, fy = face(76, 88, 80, 80)
    return (ring(116, 128, 92, 14, s, gap=56) + key(76, 88, 80, 80, m) + F(a, ci(fx, fy, 11))
            + comet(214, 128, 18, m, a, mid=1.4, side=0.8))


@comp("ACD", "Touche tampon filante", "La touche file, le tampon sur sa face.")
def _(m, s, a):
    fx, fy = face(96, 56, 136, 136)
    return key(96, 56, 136, 136, m) + ring(fx, fy, 22, 9, s, a, gap=60, det=6) + trails(80, 124, (-32, 0, 32), (36, 60, 36), s)


@comp("BCD", "Touche coupée filante", "La touche file, la ligne coupée sur sa face.")
def _(m, s, a):
    return key(96, 56, 136, 136, m) + cut(120, 208, 103, 24, 172, s, a) + trails(80, 124, (-32, 0, 32), (36, 60, 36), s)


@comp("BCD", "Espace filante", "Sur la barre d'espace, la ligne coupée file en point.")
def _(m, s, a):
    return key(24, 96, 208, 92, m) + lcut(60, 128, 16, 150, s) + F(a, ci(180, 130, 15))


# Les quatre
@comp("ABCD", "Touche complète", "Sur la touche : le tampon, la ligne qui le traverse, le point qui s'en va.")
def _(m, s, a):
    return key(40, 44, 176, 168, m) + ring(110, 117, 30, 11, s, gap=60) + lcut(98, 110, 14, 150, m) + F(a, ci(172, 106, 14))


@comp("ABCD", "Emblème", "Le tampon, la touche, la ligne coupée et le point, emboîtés.")
def _(m, s, a):
    fx, fy = face(72, 72, 112, 108)
    return (ring(128, 128, 100, 16, m, gap=50) + key(72, 72, 112, 108, s)
            + lcut(90, fy - 8, 16, 150, m) + F(a, ci(170, fy - 10, 13)) + F(a, ci(220, 128, 10)))


@comp("ABCD", "Touche ronde complète", "Une touche ronde, le tampon, la coupe et le point.")
def _(m, s, a):
    return (F(m, ci(128, 128, 100) + ci(128, 116, 72), EO) + ring(128, 116, 46, 12, s, gap=60)
            + lcut(96, 109, 14, 160, m) + F(a, ci(184, 100, 13)))


@comp("ABCD", "Insigne", "Dans le tampon, la touche porte une comète à traînée coupée.")
def _(m, s, a):
    fx, fy = face(64, 64, 128, 124)
    return (ring(128, 128, 104, 12, s, a, gap=40, det=10) + key(64, 64, 128, 124, m)
            + F(a, ci(152, fy - 4, 15)) + lcut(86, fy - 11, 14, 128, s) + trails(124, fy - 4, (-16, 16), (22, 22), s, 6))


def tile(fn):
    inner = fn("k", "q", "R")
    return (F("p", rr(28, 28, 200, 200, 46))
            + f'<g transform="translate(128 128) scale(.62) translate(-128 -128)">{inner}</g>')


def marks():
    """[(num, combo, name, idea, version, body)] for the 96 proposals."""
    out = []
    for i, (combo, name, idea, fn) in enumerate(C):
        out.append((2 * i + 1, combo, name, idea, "Seul", fn("p", "q", "r")))
        out.append((2 * i + 2, combo, name, idea, "Tuile", tile(fn)))
    return out


def main():
    ms = marks()
    for pal in PALETTES:
        d = HERE / "svg4" / pal
        d.mkdir(parents=True, exist_ok=True)
        bg = PALETTES[pal][1]
        for num, combo, name, _, ver, body in ms:
            (d / f"{num:03d}.svg").write_text(
                f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">\n<title>{num:03d} {name} ({ver})</title>\n'
                f'<rect width="256" height="256" fill="{bg}"/>\n{paint(body, pal)}\n</svg>\n', encoding="utf-8")
    print(f"{len(ms)} proposals x {len(PALETTES)} palettes")


if __name__ == "__main__":
    main()
