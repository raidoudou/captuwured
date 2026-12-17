"""Round 6: 24 logo concepts for the new name, CaptUwUred (Captured + UwU).

Writes one SVG per concept in svg6/ and the board index6.html.
Run: python docs/design/logos/gen6.py
"""
from html import escape
from pathlib import Path

HERE = Path(__file__).parent
INK, PAP, ACC = "currentColor", "var(--pap,#fff)", "var(--acc,#E5322D)"
FONT = "Inter Tight,Segoe UI Variable Display,Segoe UI,sans-serif"


def f(n):
    return f"{n:.1f}".rstrip("0").rstrip(".")


def U(x, y, w, h):
    r = w / 2
    return f"M{f(x-r)} {f(y)}V{f(y+h-r)}A{f(r)} {f(r)} 0 0 0 {f(x+r)} {f(y+h-r)}V{f(y)}"


def om(x, y, w):
    r = w / 4
    return f"M{f(x-w/2)} {f(y)}A{f(r)} {f(r)} 0 0 0 {f(x)} {f(y)}A{f(r)} {f(r)} 0 0 0 {f(x+w/2)} {f(y)}"


def zig(x, y, w, h):
    pts = [(x - w / 2, y), (x - w / 4, y + h), (x, y + h * 0.3), (x + w / 4, y + h), (x + w / 2, y)]
    return "M" + "L".join(f"{f(a)} {f(b)}" for a, b in pts)


def st(d, col, w, cap="round"):
    return (f'<path d="{d}" fill="none" stroke="{col}" stroke-width="{f(w)}" '
            f'stroke-linecap="{cap}" stroke-linejoin="round"/>')


def face(cx, cy, s=1.0, sw=14, col=INK, mouth=None):
    eyes = U(cx - 40 * s, cy - 30 * s, 30 * s, 38 * s) + U(cx + 40 * s, cy - 30 * s, 30 * s, 38 * s)
    return st(eyes, col, sw) + st(om(cx, cy + 20 * s, 52 * s), mouth or col, sw)


def corners(a, b, ln, sw, col=INK):
    d = (f"M{a} {a+ln}V{a}H{a+ln}M{b-ln} {a}H{b}V{a+ln}"
         f"M{b} {b-ln}V{b}H{b-ln}M{a+ln} {b}H{a}V{b-ln}")
    return st(d, col, sw)


def circ(x, y, r, col):
    return f'<circle cx="{f(x)}" cy="{f(y)}" r="{f(r)}" fill="{col}"/>'


def rect(x, y, w, h, rx, col, extra=""):
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="{col}"{extra}/>'


def text(x, y, size, body, weight=700, extra=""):
    return (f'<text x="{x}" y="{y}" text-anchor="middle" font-family="{FONT}" font-size="{size}" '
            f'font-weight="{weight}" fill="{INK}"{extra}>{body}</text>')


PIX = [
    "................",
    ".XXX........XXX.",
    ".X............X.",
    ".X............X.",
    "...X..X..X..X...",
    "...X..X..X..X...",
    "...X..X..X..X...",
    "....XX....XX....",
    "................",
    "....A..AA..A....",
    ".....AA..AA.....",
    "................",
    ".X............X.",
    ".X............X.",
    ".XXX........XXX.",
    "................",
]


def pixel():
    out = []
    for y, row in enumerate(PIX):
        for x, c in enumerate(row):
            if c != ".":
                out.append(f'<rect x="{x*16}" y="{y*16}" width="16" height="16" fill="{INK if c == "X" else ACC}"/>')
    return '<g shape-rendering="crispEdges">' + "".join(out) + "</g>"


def clap():
    stripes = "".join(f'<path d="M{x} 72H{x+22}L{x+6} 104H{x-16}Z" fill="{PAP}"/>' for x in (66, 114, 162, 210))
    return (rect(32, 108, 192, 112, 14, INK)
            + f'<g transform="rotate(-12 32 104)"><clipPath id="cl"><rect x="32" y="72" width="192" height="32" rx="6"/></clipPath>'
            + rect(32, 72, 192, 32, 6, ACC) + f'<g clip-path="url(#cl)">{stripes}</g></g>'
            + face(128, 166, 0.85, 13, PAP))


CAT_HEAD = ("M40 206C22 170 26 132 40 112L46 30L102 78C118 72 138 72 154 78L210 30L216 112"
            "C230 132 234 170 216 206C190 236 66 236 40 206Z")
PAD = ("M64 72H192C228 72 244 104 248 150C252 196 232 214 212 214C192 214 180 190 168 176H88"
       "C76 190 64 214 44 214C24 214 4 196 8 150C12 104 28 72 64 72Z")

FAMS = {
    "Le visage UwU": "Les deux U deviennent des yeux fermés de plaisir, le w une bouche de chat. Le visage se loge dans un objet de capture.",
    "La lettre U": "Le U seul porte le nom : il attrape, il cadre, il regarde.",
    "Le w": "Le petit w du milieu, en bouche de chat ω ou en zigzag, comme signature.",
    "Objets de capture": "Les objets du métier (photo, clap, écran, fenêtre) avec le visage dedans.",
    "Mascottes": "Un personnage à part entière, pour l'icône d'app, les stickers et les écrans vides.",
    "Logotypes": "Le nom écrit, avec UwU mis en avant au milieu de Capt…red.",
}

# number: (name, family, idea, svg body)
C = {
    1: ("Viseur UwU", "Le visage UwU",
        "Le visage cadré par les quatre coins d'un viseur : on capture un moment content.",
        corners(28, 228, 44, 16) + face(128, 124, 1.4, 18, INK, ACC)),
    2: ("Point rec", "Le visage UwU",
        "Le visage dans un grand rond, avec le voyant rouge d'enregistrement allumé à côté.",
        circ(120, 136, 100, INK) + face(120, 134, 1.2, 16, PAP) + circ(214, 44, 20, ACC)),
    3: ("Joues roses", "Le visage UwU",
        "Une tuile d'app avec le visage et deux joues rouges. La plus « kawaii » de la série.",
        rect(24, 24, 208, 208, 56, INK) + face(128, 124, 1.3, 17, PAP)
        + f'<ellipse cx="54" cy="156" rx="15" ry="9" fill="{ACC}"/><ellipse cx="202" cy="156" rx="15" ry="9" fill="{ACC}"/>'),
    4: ("Appareil content", "Le visage UwU",
        "Un appareil photo dont la façade sourit. Le voyant rec fait office de fossette.",
        st("M24 104A28 28 0 0 1 52 76H88L100 50H156L168 76H204A28 28 0 0 1 232 104V188A28 28 0 0 1 204 216H52A28 28 0 0 1 24 188Z", INK, 16)
        + face(128, 148, 1.0, 14) + circ(204, 102, 10, ACC)),
    5: ("U qui attrape", "La lettre U",
        "Le U recueille le point rec dans son creux : littéralement, il l'a capturé.",
        st(U(128, 40, 150, 172), INK, 36) + circ(128, 140, 30, ACC)),
    6: ("UwU dessiné", "La lettre U",
        "Les trois lettres tracées au même trait, le w en rouge plus bas, comme une minuscule entre deux capitales.",
        st(U(48, 80, 48, 96) + U(208, 80, 48, 96), INK, 20) + st(zig(128, 104, 56, 72), ACC, 20)),
    7: ("Paupières", "La lettre U",
        "Rien que les deux U, très gras : des yeux plissés de bonheur. Le point rouge fait le nez.",
        st(U(76, 64, 64, 100) + U(180, 64, 64, 100), INK, 28) + circ(128, 200, 16, ACC)),
    8: ("Aimant", "La lettre U",
        "Le U en aimant de dessin animé, pôles rouges, qui attire un point : capter.",
        st(U(128, 100, 120, 112), INK, 44, "butt") + st("M68 60V101M188 60V101", ACC, 44, "butt")
        + circ(128, 46, 16, INK)),
    9: ("w cerclé", "Le w",
        "Le w en zigzag dans un anneau, comme une signature sur un bouton.",
        st("M128 24A104 104 0 1 1 127.9 24Z", INK, 16) + st(zig(128, 96, 116, 72), ACC, 22)),
    10: ("Bouton rec ω", "Le w",
         "Le gros bouton rouge d'enregistrement, qui sourit avec une bouche de chat.",
         st("M128 20A108 108 0 1 1 127.9 20Z", INK, 12) + circ(128, 128, 84, ACC) + st(om(128, 114, 100), PAP, 20)),
    11: ("Museau", "Le w",
         "Le nez et la bouche ω d'un chat, avec ses moustaches. Le visage réduit à l'essentiel.",
         f'<path d="M104 92H152L128 120Z" fill="{ACC}" stroke="{ACC}" stroke-width="12" stroke-linejoin="round"/>'
         + st(om(128, 130, 140), INK, 24) + st("M16 112L48 120M16 152L48 144M240 112L208 120M240 152L208 144", INK, 10)),
    12: ("ω sur la timeline", "Le w",
         "Le sourire ω au-dessus d'une timeline où un clip est sélectionné : l'éditeur de l'app.",
         st(om(128, 72, 150), ACC, 24) + rect(24, 158, 208, 12, 6, INK) + rect(80, 138, 96, 52, 10, INK)),
    13: ("Polaroid", "Objets de capture",
         "Une photo instantanée dont le sujet est le visage UwU : le souvenir capturé.",
         st("M54 20H202A14 14 0 0 1 216 34V222A14 14 0 0 1 202 236H54A14 14 0 0 1 40 222V34A14 14 0 0 1 54 20Z", INK, 14)
         + rect(60, 40, 136, 136, 4, INK) + face(128, 106, 0.9, 13, PAP) + circ(128, 206, 8, ACC)),
    14: ("Clap", "Objets de capture",
         "Un clap de tournage, claquette rouge rayée, avec le visage sur l'ardoise.",
         clap()),
    15: ("Écran à oreilles", "Objets de capture",
         "Un moniteur avec des oreilles de chat. L'écran de jeu devient le personnage.",
         f'<path d="M46 62L62 20L102 58ZM210 62L194 20L154 58Z" fill="{INK}" stroke="{INK}" stroke-width="8" stroke-linejoin="round"/>'
         + st("M46 56H210A18 18 0 0 1 228 74V174A18 18 0 0 1 210 192H46A18 18 0 0 1 28 174V74A18 18 0 0 1 46 56Z", INK, 16)
         + st("M128 192V220M92 222H164", INK, 16) + face(128, 122, 0.9, 13, INK, ACC)),
    16: ("Fenêtre", "Objets de capture",
         "Une fenêtre Windows dont le contenu sourit. Le premier bouton de la barre est rouge.",
         st("M42 40H214A18 18 0 0 1 232 58V198A18 18 0 0 1 214 216H42A18 18 0 0 1 24 198V58A18 18 0 0 1 42 40ZM24 84H232", INK, 14)
         + circ(52, 62, 8, ACC) + circ(78, 62, 8, INK) + circ(104, 62, 8, INK) + face(128, 150, 0.9, 13)),
    17: ("Chat-caméra", "Mascottes",
         "Une caméra avec des oreilles de chat, l'objectif comme un grand œil curieux.",
         f'<path d="M36 96L56 36L108 88ZM220 96L200 36L148 88Z" fill="{INK}" stroke="{INK}" stroke-width="12" stroke-linejoin="round"/>'
         + rect(24, 84, 208, 136, 30, INK) + circ(128, 154, 52, PAP) + circ(128, 154, 34, INK)
         + circ(114, 140, 9, PAP) + circ(202, 112, 11, ACC)),
    18: ("Tête de chat", "Mascottes",
         "Une tête de chat pleine, visage UwU et joues rouges. Lisible même en tout petit.",
         f'<path d="{CAT_HEAD}" fill="{INK}" stroke="{INK}" stroke-width="10" stroke-linejoin="round"/>'
         + face(128, 150, 1.0, 15, PAP)
         + f'<ellipse cx="70" cy="174" rx="13" ry="8" fill="{ACC}"/><ellipse cx="186" cy="174" rx="13" ry="8" fill="{ACC}"/>'),
    19: ("Pixel UwU", "Mascottes",
         "Le visage en pixels dans un viseur pixel : clin d'œil aux jeux rétro.",
         pixel()),
    20: ("Manette", "Mascottes",
         "Une manette qui sourit à la place des boutons : on parle à des joueurs.",
         f'<path d="{PAD}" fill="{INK}"/>' + face(128, 122, 0.8, 12, PAP, ACC)),
    21: ("Visage et nom", "Logotypes",
         "Le visage au-dessus du nom complet, UwU en rouge au milieu de Capt…red.",
         face(128, 96, 1.1, 16, INK, ACC)
         + text(128, 206, 40, f'Capt<tspan fill="{ACC}">UwU</tspan>red', extra=' textLength="224" lengthAdjust="spacingAndGlyphs"')),
    22: ("Empilé", "Logotypes",
         "Capt / UwU / red sur trois lignes : le jeu de mots se lit de haut en bas.",
         text(128, 74, 48, "Capt") + st(U(56, 100, 48, 84) + U(200, 100, 48, 84), ACC, 16)
         + st(zig(128, 122, 56, 62), ACC, 16) + text(128, 234, 48, "red")),
    23: ("Monogramme CU", "Logotypes",
         "Un C ouvert qui tient un U rouge : les initiales, et le U qu'on capture.",
         st("M201.5 66.3A96 96 0 1 0 201.5 189.7", INK, 30) + st(U(136, 78, 72, 96), ACC, 26)),
    24: ("Sticker", "Logotypes",
         "Une étiquette avec UwU dessiné et « captured » dessous, pour les autocollants et le site.",
         rect(16, 40, 224, 176, 40, INK) + st(U(58, 72, 44, 80) + U(198, 72, 44, 80), PAP, 18)
         + st(zig(128, 96, 52, 56), ACC, 18)
         + f'<text x="128" y="192" text-anchor="middle" font-family="{FONT}" font-size="30" font-weight="600" fill="{PAP}">captured</text>'),
}


def svg_file(body):
    body = body.replace(INK, "#111111").replace(PAP, "#FFFFFF").replace(ACC, "#E5322D")
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">{body}</svg>\n'


def mark(i, cls="m"):
    body = C[i][3].replace('id="cl"', f'id="cl{cls}"').replace("url(#cl)", f"url(#cl{cls})")
    return f'<svg class="{cls}" viewBox="0 0 256 256" aria-hidden="true">{body}</svg>'


def card(i):
    name, _, idea, _ = C[i]
    sizes = "".join(f'<span class="sz" style="--s:{s}px">{mark(i, f"t{s}")}<em>{s}</em></span>' for s in (48, 32, 16))
    return (f'<article class="c" id="logo-{i:02d}"><div class="st">{mark(i)}</div>'
            f'<h3><b>{i:02d}</b> {escape(name)}</h3><p>{escape(idea)}</p><div class="sizes">{sizes}</div></article>')


def main():
    out = HERE / "svg6"
    out.mkdir(exist_ok=True)
    for i, v in C.items():
        (out / f"{i:02d}.svg").write_text(svg_file(v[3]), encoding="utf-8")
    sections = "".join(
        f'<section class="band"><div class="in"><h2>{escape(fam)}</h2><p class="fd">{escape(desc)}</p><div class="grid">'
        + "".join(card(i) for i, v in C.items() if v[1] == fam) + "</div></div></section>"
        for fam, desc in FAMS.items())
    tray = "".join(f'<a href="#logo-{i:02d}" title="{i:02d} {escape(v[0])}">{mark(i, "ti")}</a>' for i, v in C.items())
    (HERE / "index6.html").write_text(TEMPLATE.replace("%SECTIONS%", sections).replace("%TRAY%", tray), encoding="utf-8")
    print("svg6/ and index6.html written")


TEMPLATE = """<!DOCTYPE html>
<html lang="fr"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Planche de logos CaptUwUred</title>
<link rel="preconnect" href="https://fonts.googleapis.com"><link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="https://fonts.googleapis.com/css2?family=Inter+Tight:wght@600;700&family=Inter:wght@400;500;600&display=swap" rel="stylesheet">
<style>
:root{color-scheme:light dark;--bg:light-dark(#fff,#111214);--ink:light-dark(#111,#f1f1f1);--mut:light-dark(#5c5f66,#a9acb2);--line:light-dark(#e4e5e8,#2a2c31);--card:light-dark(#f4f5f7,#1a1b1f);--acc:light-dark(#e5322d,#ff5a4e);--pap:var(--card)}
:root[data-theme=light]{color-scheme:light}:root[data-theme=dark]{color-scheme:dark}
:root[data-mono]{--acc:var(--ink)}
*{box-sizing:border-box;min-width:0}
body{margin:0;background:var(--bg);color:var(--ink);font:16px/1.55 Inter,"Segoe UI",system-ui,sans-serif}
.band{padding:clamp(24px,3.5vw,44px) max(5vw,16px)}
.in{max-width:1240px;margin:0 auto}
h1,h2,h3{font-family:"Inter Tight","Segoe UI Variable Display","Segoe UI",sans-serif;line-height:1.08;margin:0}
h1{font-size:clamp(34px,5vw,54px);font-weight:700;letter-spacing:-.02em}
h1 span{color:var(--acc)}
h2{font-size:clamp(22px,2.6vw,28px);font-weight:600}
h3{font-size:17px;font-weight:600}
h3 b{color:var(--mut);font-weight:600;margin-right:4px}
p{margin:0;color:var(--mut)}
header p{font-size:17px;max-width:68ch;margin-top:14px;color:var(--ink)}
.fd{margin:6px 0 18px;max-width:70ch}
.bar{display:flex;flex-wrap:wrap;gap:8px;margin-top:20px}
.bar button{font:500 15px Inter,sans-serif;color:var(--ink);background:none;border:1px solid var(--line);border-radius:99px;min-height:44px;padding:0 16px;cursor:pointer}
.bar button[aria-pressed=true]{background:var(--ink);color:var(--bg);border-color:var(--ink)}
button:focus-visible,a:focus-visible{outline:2px solid var(--acc);outline-offset:2px}
.tray{display:flex;flex-wrap:wrap;gap:6px;margin-top:22px}
.tray a{display:grid;place-items:center;width:52px;height:52px;border-radius:10px;background:var(--card);color:var(--ink)}
.tray svg{width:34px;height:34px}
.grid{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:16px}
.c{display:flex;flex-direction:column;gap:8px}
.st{aspect-ratio:1;background:var(--card);border-radius:14px;display:grid;place-items:center;color:var(--ink)}
.st .m{width:68%;height:68%}
.c p{font-size:15px}
.sizes{display:flex;align-items:flex-end;gap:16px;margin-top:auto;padding:10px 12px;border-radius:10px;background:var(--card)}
.sz{display:flex;flex-direction:column;align-items:center;gap:2px;color:var(--ink)}
.sz svg{width:var(--s);height:var(--s)}
.sz em{font:500 12px Inter,sans-serif;font-style:normal;color:var(--mut)}
@media(max-width:1000px){.grid{grid-template-columns:repeat(2,minmax(0,1fr))}}
@media(max-width:480px){.grid{grid-template-columns:minmax(0,1fr)}}
</style></head>
<body>
<header class="band"><div class="in">
<h1>Capt<span>UwU</span>red · 24 logos</h1>
<p>Le nom marie <i>captured</i> (ce que fait l'app) et <i>UwU</i> (le visage content, yeux fermés, bouche de chat). Six pistes de quatre : le visage, la lettre U, le w, les objets de capture, des mascottes et des logotypes. Chaque logo est montré en grand puis à 48, 32 et 16 px.</p>
<div class="bar">
<button data-k="mono" data-v="" aria-pressed="true">Couleur</button><button data-k="mono" data-v="1" aria-pressed="false">Noir seul</button>
<button data-k="theme" data-v="" aria-pressed="true">Thème système</button><button data-k="theme" data-v="light" aria-pressed="false">Clair</button><button data-k="theme" data-v="dark" aria-pressed="false">Sombre</button>
</div>
<nav class="tray" aria-label="Aller à un logo">%TRAY%</nav>
</div></header>
%SECTIONS%
<footer class="band"><div class="in"><p>Fichiers : gen6.py dessine les 24 marques (svg6/NN.svg, noir #111 et rouge #E5322D) et construit cette page.</p></div></footer>
<script>{
const r=document.documentElement;
document.querySelectorAll('.bar button').forEach(b=>b.addEventListener('click',()=>{
const k=b.dataset.k,v=b.dataset.v;
if(k==='mono'){v?r.setAttribute('data-mono',''):r.removeAttribute('data-mono')}else{v?r.setAttribute('data-theme',v):r.removeAttribute('data-theme')}
document.querySelectorAll(`.bar button[data-k="${k}"]`).forEach(x=>x.setAttribute('aria-pressed',x===b));
}));
}</script>
</body></html>
"""

if __name__ == "__main__":
    main()
