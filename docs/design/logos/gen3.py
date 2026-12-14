"""Round 3: 24 new rich marks, unrelated to the kept four (01, 06, 20, 22).

Same conventions as gen2.py (data-c / data-s with p, q, r, k, R) and the
same palettes (docs/design/palettes.json). Files: svg3/<palette>/NN.svg.
"""
from math import cos, sin, radians

from gen2 import HERE, PALETTES, F, S, G, EO, RC, RJ, ann, rr, ci, play, poly, pol, pt, n, paint

M = {}


def add(i, name, fam, idea, *items):
    M[i] = (name, fam, idea, "".join(items))


def K(d, w=5):
    """Knock-out separator stroke (ground colour)."""
    return S("k", d, w, ' stroke-linejoin="round"')


def tri_on(o, u, v, s0, t0, t1, s1):
    """Play triangle drawn on a plane (origin o, axes u, v)."""
    P = lambda s, t: (o[0] + s * u[0] + t * v[0], o[1] + s * u[1] + t * v[1])
    return poly(P(s0, t0), P(s0, t1), P(s1, (t0 + t1) / 2))


# ---- Le temps -------------------------------------------------------------
T = "Le temps"
add(1, "Cassette", T,
    "La cassette qu'on rembobine ; une bobine est un voyant rec.",
    F("p", rr(28, 58, 200, 140, 18)),
    F("k", rr(48, 78, 160, 68, 12)),
    F("r", ci(92, 112, 24)), F("k", ci(92, 112, 8)),
    F("q", ci(164, 112, 24)), F("k", ci(164, 112, 8)),
    S("q", "M92 136H164", 4),
    F("q", poly((84, 170), (172, 170), (184, 198), (72, 198))),
    F("k", ci(44, 72, 4) + ci(212, 72, 4)))

add(2, "Boomerang", T,
    "Ce qu'on lance revient toujours : le replay.",
    S("p", "M64 66Q140 92 184 128", 40, RC),
    S("q", "M184 128Q140 164 64 190", 40, RC),
    S("r", f"M{pt(pol(128, 128, 104, 166))}A104 104 0 0 1 {pt(pol(128, 128, 104, 194))}", 10, RC),
    S("r", f"M{pt(pol(150, 128, 112, 172))}A112 112 0 0 1 {pt(pol(150, 128, 112, 188))}", 10, RC))

add(3, "Écho", T,
    "Trois lectures superposées : le moment, rejoué.",
    G((4, 0),
      F("q", play(36, 128, 120)),
      F("k", play(64, 128, 136)),
      F("p", play(72, 128, 120)),
      F("k", play(100, 128, 136)),
      F("r", play(108, 128, 120))))

_inf = "M128 128C96 80 40 80 40 128C40 176 96 176 128 128C160 80 216 80 216 128C216 176 160 176 128 128"
add(4, "Infini", T,
    "Le tampon ne s'arrête jamais ; une boucle s'allume quand on clippe.",
    S("p", "M128 128C96 80 40 80 40 128C40 176 96 176 128 128", 26),
    S("r", "M128 128C160 80 216 80 216 128C216 176 160 176 128 128", 26),

    F("q", ci(72, 128, 12)))

# ---- Les lettres ----------------------------------------------------------
L = "Les lettres"
_o0, _o1 = pol(128, 128, 88, 40), pol(128, 128, 88, -40)
_i0, _i1 = pol(128, 128, 56, -40), pol(128, 128, 56, 30)
add(5, "C trombone", L,
    "Le C de Clipper plié comme un trombone : un clip, littéralement.",
    S("p", f"M{pt(_o0)}A88 88 0 1 1 {pt(_o1)}A16 16 0 0 0 {pt(_i0)}", 18, RC),
    S("p", f"M{pt(_i0)}A56 56 0 1 0 {pt(_i1)}", 18, RC),
    S("q", ci(128, 128, 30), 6),
    F("r", ci(128, 128, 16)))

add(6, "RC entrelacés", L,
    "Un R et un C noués : la jambe du R passe par-dessus le C.",
    S("q", f"M{pt(pol(128, 128, 84, 40))}A84 84 0 1 1 {pt(pol(128, 128, 84, -40))}", 30),
    S("p", "M104 180V80H136A26 26 0 0 1 136 132H104", 24),
    S("k", "M148 150L188 196", 40),
    S("r", "M128 132L190 202", 24))

add(7, "R découpé", L,
    "Un R en papier découpé : trois pièces qui se superposent.",
    F("q", rr(60, 40, 112, 120, 56)),
    F("k", rr(92, 72, 52, 56, 26)),
    F("p", rr(52, 36, 44, 184, 6)),
    F("r", poly((104, 140), (150, 140), (212, 220), (166, 220))))

add(8, "Élément Rc", L,
    "Une case du tableau périodique : l'élément Rc, le clip.",
    F("p", rr(32, 32, 192, 192, 26) + rr(44, 44, 168, 168, 16), EO),
    F("q", rr(60, 60, 36, 10, 5)),
    S("p", "M76 190V96H108A23 23 0 0 1 108 142H76 M100 142L132 190", 22),
    S("r", f"M{pt(pol(172, 168, 20, -50))}A20 20 0 1 0 {pt(pol(172, 168, 20, 50))}", 13, RC))

# ---- La capture -----------------------------------------------------------
C = "La capture"
add(9, "Écran CRT", C,
    "Le vieil écran du joueur, ses lignes de balayage, et le voyant rec.",
    F("q", poly((100, 196), (156, 196), (168, 220), (88, 220))),
    F("p", rr(28, 36, 200, 160, 30)),
    F("q", rr(48, 54, 160, 124, 22)),
    *[S("k", f"M56 {y}H200", 3) for y in range(68, 172, 12)],
    F("p", play(112, 116, 48)),
    F("r", ci(186, 76, 10)))

_blades = []
for k in range(6):
    a = 60 * k
    v0, v1 = pol(128, 128, 32, a), pol(128, 128, 32, a + 60)
    o0, o1 = pol(128, 128, 96, a + 30), pol(128, 128, 96, a + 90)
    _blades.append(F("p" if k % 2 else "q",
                     f"M{pt(v0)}L{pt(v1)}L{pt(o1)}A96 96 0 0 0 {pt(o0)}Z"))
_seps = "".join(K(f"M{pt(pol(128, 128, 32, 60 * k))}L{pt(pol(128, 128, 98, 60 * k + 30))}", 5) for k in range(6))
add(10, "Diaphragme", C,
    "Un diaphragme qui s'ouvre sur le voyant rec.",
    F("r", ci(128, 128, 40)),
    *_blades, _seps,
    S("p", ci(128, 128, 106), 8))

_cur = "M170 152V222L187 206L199 232L213 226L201 201H225Z"
add(11, "Sélection", C,
    "La zone de capture, ses poignées, et le curseur qui la tient.",
    S("q", "M50 66H206V190H50Z", 7, ' stroke-dasharray="16 10"'),
    *[F("p", rr(x - 11, y - 11, 22, 22, 4)) for x, y in ((50, 66), (206, 66), (50, 190))],
    F("p", ci(128, 128, 18)),
    S("k", _cur, 12, ' stroke-linejoin="round"'),
    F("r", _cur))

add(12, "Instantané", C,
    "Une photo instantanée du jeu : le moment, sorti de l'écran.",
    G((0, 0),
      f'<g transform="rotate(-6 128 128)">',
      F("q", rr(52, 28, 152, 200, 10)),
      F("p", rr(66, 42, 124, 124, 4)),
      F("r", ci(160, 78, 14)),
      F("q", poly((66, 166), (106, 108), (130, 140), (150, 118), (190, 166))),
      "</g>"))

# ---- Le jeu ---------------------------------------------------------------
J = "Le jeu"
add(13, "Croix directionnelle", J,
    "La croix de la manette ; la flèche de droite est un bouton lecture.",
    F("p", rr(36, 96, 184, 64, 14)), F("p", rr(96, 36, 64, 184, 14)),
    F("q", poly((128, 52), (142, 76), (114, 76))),
    F("q", poly((128, 204), (114, 180), (142, 180))),
    F("q", poly((52, 128), (76, 114), (76, 142))),
    F("r", poly((206, 128), (180, 113), (180, 143))),
    F("k", ci(128, 128, 20)))

_L, _A, _B, _R = (48, 96), (88, 56), (168, 56), (208, 96)
_G1, _G2, _P = (108, 96), (148, 96), (128, 208)
add(14, "Butin", J,
    "Le butin d'un raid : une gemme taillée, et ton meilleur moment.",
    G((0, -4),
      F("q", poly(_L, _A, _G1)), F("r", poly(_A, _B, _G2, _G1)), F("q", poly(_B, _R, _G2)),
      F("p", poly(_L, _G1, _P)), F("q", poly(_G1, _G2, _P)), F("p", poly(_G2, _R, _P)),
      K(f"M{pt(_L)}L{pt(_R)} M{pt(_A)}L{pt(_G1)}L{pt(_P)}L{pt(_G2)}L{pt(_B)}", 4)),
    F("r", "M206 28L211 43L226 48L211 53L206 68L201 53L186 48L201 43Z"))

add(15, "Casque de raid", J,
    "Le casque d'un raid, sa fente en T et sa crête.",
    F("q", rr(114, 22, 28, 60, 14)),
    F("p", "M48 196V122A80 80 0 0 1 208 122V196A14 14 0 0 1 194 210H156L142 186H114L100 210H62A14 14 0 0 1 48 196Z"
       " M76 116H180A12 12 0 0 1 180 140H140V174H116V140H76A12 12 0 0 1 76 116Z", EO),
    F("r", ci(128, 84, 10)))

add(16, "Bannière", J,
    "La bannière de la guilde, frappée du bouton lecture.",
    S("q", "M64 40V226", 10, RC),
    F("p", "M64 44C112 26 160 60 208 44L182 96L208 148C160 164 112 130 64 148Z"
       + play(108, 96, 46), EO),
    F("r", ci(64, 30, 12)))

# ---- Le signal ------------------------------------------------------------
Sg = "Le signal"
add(17, "Radar", Sg,
    "Le radar tourne en permanence et repère le moment.",
    S("q", ci(128, 128, 96), 8), S("q", ci(128, 128, 62), 5),
    S("q", "M128 40V216 M40 128H216", 3),
    F("q", f"M128 128L{pt(pol(128, 128, 92, -100))}A92 92 0 0 1 {pt(pol(128, 128, 92, -65))}Z"),
    F("p", f"M128 128L{pt(pol(128, 128, 92, -65))}A92 92 0 0 1 {pt(pol(128, 128, 92, -30))}Z"),
    F("r", ci(*pol(128, 128, 72, -40), 11)),
    F("q", ci(*pol(128, 128, 50, 140), 7)),
    F("p", ci(128, 128, 9)))

add(18, "Œil", Sg,
    "Un œil qui ne cligne jamais : il a tout vu, il peut tout rejouer.",
    F("p", "M20 128Q128 20 236 128Q128 236 20 128Z"),
    F("k", ci(128, 128, 54)),
    F("q", ci(128, 128, 48)),
    F("r", ci(128, 128, 24)),
    F("k", ci(114, 114, 8)))

_hx = [pol(128, 128, 100, -90 + 60 * k) for k in range(6)]
_bolt = "M140 46L94 136H124L110 210L166 114H134L158 46Z"
add(19, "Hexagone éclair", Sg,
    "La vitesse de l'encodage matériel : un éclair dans un hexagone.",
    *[F("p" if k % 2 else "q", poly((128, 128), _hx[k], _hx[(k + 1) % 6])) for k in range(6)],
    K("".join(f"M128 128L{pt(h)}" for h in _hx), 4),
    S("k", _bolt, 14, ' stroke-linejoin="round"'),
    F("r", _bolt))


def star(rs, cx=128, cy=128, a0=-90):
    m = len(rs)
    return poly(*[pol(cx, cy, r, a0 + 360 * k / m) for k, r in enumerate(rs)])


add(20, "Éclat", Sg,
    "Le moment fort : un éclat autour du bouton rec.",
    F("q", star([84, 30] * 4, a0=-45)),
    F("p", star([110, 30] * 4)),
    F("k", ci(128, 128, 50)),
    F("p", ci(128, 128, 43)),
    F("r", ci(128, 128, 24)))

# ---- La forme -------------------------------------------------------------
Fo = "La forme"
_top, _ur, _lr, _bot, _ll, _ul, _c = (128, 32), (211.14, 80), (211.14, 176), (128, 224), (44.86, 176), (44.86, 80), (128, 128)
add(21, "Cube", Fo,
    "Un cube en perspective ; sur sa face éclairée, la lecture.",
    F("q", poly(_top, _ur, _c, _ul)),
    F("p", poly(_ul, _c, _bot, _ll)),
    F("r", poly(_c, _ur, _lr, _bot)),
    K(f"M{pt(_ul)}L{pt(_c)}L{pt(_ur)} M{pt(_c)}L{pt(_bot)}", 4),
    F("k", tri_on(_c, (83.14, -48), (0, 96), 0.3, 0.27, 0.73, 0.72)))

add(22, "Images", Fo,
    "Image après image, le clip s'empile vers toi.",
    G((-6, 11),
      *[F("k", rr(x - 6, y - 6, 116, 90, 19)) + F(c, rr(x, y, 104, 78, 14))
        for (x, y), c in zip(((124, 36), (96, 64), (68, 92), (40, 120)), "qqpr")],
      F("k", play(80, 159, 36))))

_A2, _B2, _T2, _C2 = (56, 44), (56, 212), (201.5, 128), (100, 118)
add(23, "Origami", Fo,
    "Un bouton lecture plié en papier : trois facettes, trois tons.",
    F("p", poly(_A2, _B2, _C2)), F("q", poly(_A2, _T2, _C2)), F("r", poly(_B2, _T2, _C2)),
    K(f"M{pt(_A2)}L{pt(_C2)}L{pt(_B2)} M{pt(_C2)}L{pt(_T2)}", 4))

_bl = []
for k in range(7):
    a = 360 * k / 7
    _bl.append(F("p", f"M{pt(pol(128, 128, 28, a))}Q{pt(pol(128, 128, 70, a - 12))} {pt(pol(128, 128, 92, a + 18))}"
                      f"A92 92 0 0 1 {pt(pol(128, 128, 92, a + 40))}Q{pt(pol(128, 128, 62, a + 34))} {pt(pol(128, 128, 28, a + 30))}Z"))
add(24, "Turbine", Fo,
    "Le ventilateur du GPU : c'est lui qui encode, en continu.",
    S("q", ci(128, 128, 106), 10),
    *_bl,
    F("k", ci(128, 128, 32)),
    F("r", ci(128, 128, 24)))


def main():
    for pal in PALETTES:
        d = HERE / "svg3" / pal
        d.mkdir(parents=True, exist_ok=True)
        bg = PALETTES[pal][1]
        for i, (name, _, _, body) in M.items():
            (d / f"{i:02d}.svg").write_text(
                f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">\n<title>{i:02d} {name}</title>\n'
                f'<rect width="256" height="256" fill="{bg}"/>\n{paint(body, pal)}\n</svg>\n', encoding="utf-8")
    print(f"{len(M)} marks x {len(PALETTES)} palettes")


if __name__ == "__main__":
    main()
