"""Build the board of the 24 logo concepts: docs/design/logos/index.html."""
from html import escape
from pathlib import Path

import gen

HERE = Path(__file__).parent
PICKS = [1, 10, 20]
WHY = {
    1: "Le cœur du produit (le tampon qui tourne, le clip qu'on en détache) en une forme simple, qui tient à 16 px.",
    10: "La plus appropriable : un R lisible au premier coup d'œil, avec une idée cachée qu'on découvre ensuite.",
    20: "Parle du geste (Alt+F10) et reprend la touche de l'interface : relie le logo à l'app.",
}


def mark(i, cls="m"):
    body = gen.C[i][3].replace(gen.INK, "currentColor")
    return f'<svg class="{cls}" viewBox="0 0 256 256" aria-hidden="true">{body}</svg>'


def card(i):
    name, fam, idea, _ = gen.C[i]
    pick = ' <span class="pk">Recommandé</span>' if i in PICKS else ""
    sizes = "".join(f'<span class="sz" style="--s:{s}px">{mark(i, "t")}<em>{s}</em></span>' for s in (48, 32, 16))
    return (f'<article class="c" id="logo-{i:02d}"><div class="st">{mark(i)}</div>'
            f'<h3><b>{i:02d}</b> {escape(name)}{pick}</h3><p>{escape(idea)}</p>'
            f'<div class="sizes">{sizes}</div></article>')


def main():
    gen.main()
    fams = []
    for i, (_, fam, _, _) in gen.C.items():
        if fam not in fams:
            fams.append(fam)
    sections = "".join(
        f'<section class="band fam"><h2>{escape(f)}</h2><div class="grid">'
        + "".join(card(i) for i, v in gen.C.items() if v[1] == f) + "</div></section>"
        for f in fams)
    picks = "".join(
        f'<article class="lk"><div class="lu">{mark(i)}<span class="wm">Raidtech <b>Clipper</b></span></div>'
        f'<h3><b>{i:02d}</b> {escape(gen.C[i][0])}</h3><p>{escape(WHY[i])}</p></article>' for i in PICKS)
    tray = "".join(f'<span title="{i:02d} {escape(v[0])}">{mark(i, "ti")}<em>{i:02d}</em></span>' for i, v in gen.C.items())
    html = TEMPLATE.replace("%PICKS%", picks).replace("%SECTIONS%", sections).replace("%TRAY%", tray)
    (HERE / "index.html").write_text(html, encoding="utf-8")
    print("index.html written")


TEMPLATE = """<!DOCTYPE html>
<html lang="fr"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Planche de logos Raidtech Clipper</title>
<meta name="claude:search" content="Planche de 24 pistes de logo pour Raidtech Clipper, un enregistreur de clips de jeu pour Windows. Chaque piste montre la marque en grand, à 48, 32 et 16 px, avec son idée en une phrase ; un sélecteur passe du noir à la couleur et à l'icône d'application. Comprend trois choix recommandés en logotype et un test dans la zone de notification de Windows.">
<link rel="preconnect" href="https://fonts.googleapis.com"><link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="https://fonts.googleapis.com/css2?family=Inter+Tight:wght@400;600;700&family=Inter:wght@400;500;600&display=swap" rel="stylesheet">
<style>
:root{color-scheme:light dark;--bg:light-dark(#fff,#111214);--ink:light-dark(#111,#f1f1f1);--mut:light-dark(#5c5f66,#a9acb2);--line:light-dark(#e4e5e8,#2a2c31);--card:light-dark(#f4f5f7,#1a1b1f);--red:light-dark(#e5322d,#ff5a4e);--tile:#16181d}
:root[data-theme=light]{color-scheme:light}:root[data-theme=dark]{color-scheme:dark}
*{box-sizing:border-box;min-width:0}
body{margin:0;background:var(--bg);color:var(--ink);font:16px/1.55 Inter,"Segoe UI",system-ui,sans-serif;overflow-x:clip}
.band{padding:clamp(28px,4vw,56px) max(5vw,16px)}
.in{max-width:1240px;margin:0 auto}
h1,h2,h3{font-family:"Inter Tight","Segoe UI Variable Display","Segoe UI",sans-serif;line-height:1.05;margin:0}
h1{font-size:clamp(34px,5vw,52px);font-weight:700;letter-spacing:-.02em}
h2{font-size:clamp(24px,3vw,32px);font-weight:600;max-width:1240px;margin:0 auto 20px}
h3{font-size:18px;font-weight:600;margin:14px 0 4px;display:flex;gap:8px;align-items:baseline;flex-wrap:wrap}
h3 b{color:var(--mut);font-weight:600}
p{margin:0;color:var(--mut)}
header .in{display:grid;grid-template-columns:minmax(0,1.4fr) minmax(0,1fr);gap:32px;align-items:end}
header p{font-size:17px;max-width:62ch;margin-top:16px;color:var(--ink)}
.brief{display:flex;flex-wrap:wrap;gap:6px 18px;margin-top:18px;font-size:14px;color:var(--mut)}
.brief b{color:var(--ink);font-weight:600}
.modes{justify-self:end;display:flex;border:1px solid var(--line);border-radius:10px;padding:4px;gap:4px}
.modes button{font:500 15px Inter,sans-serif;color:var(--ink);background:none;border:0;border-radius:7px;min-height:44px;padding:0 18px;cursor:pointer}
.modes button[aria-pressed=true]{background:var(--ink);color:var(--bg)}
button:focus-visible{outline:2px solid var(--red);outline-offset:2px}
.picks{background:var(--ink);color:var(--bg)}
.picks h2{color:var(--bg)}
.picks p{color:color-mix(in srgb,var(--bg) 72%,transparent)}
.pr{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:20px;max-width:1240px;margin:0 auto}
.lu{display:flex;align-items:center;gap:16px;background:var(--bg);color:var(--ink);border-radius:14px;padding:28px 24px;min-height:150px}
.lu .m{width:72px;height:72px;flex:none}
.wm{font:400 clamp(22px,2.2vw,28px)/1.1 "Inter Tight","Segoe UI Variable Display",sans-serif;letter-spacing:-.01em}
.wm b{font-weight:700}
.lk h3 b{color:inherit;opacity:.6}
.grid{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:20px;max-width:1240px;margin:0 auto}
.fam+.fam{padding-top:0}
.st{aspect-ratio:1;background:var(--card);border-radius:14px;display:grid;place-items:center;color:var(--ink)}
.st .m{width:58%;height:58%}
.c p{font-size:15px}
.pk{font:600 12px/1 Inter,sans-serif;color:var(--red);border:1px solid currentColor;border-radius:99px;padding:4px 8px}
.sizes{display:flex;align-items:flex-end;gap:14px;margin-top:12px}
.sz{display:flex;flex-direction:column;align-items:center;gap:4px;color:var(--ink)}
.sz .t{width:var(--s);height:var(--s)}
.sz em{font:500 13px Inter,sans-serif;color:var(--mut);font-style:normal}
.a{fill:var(--a,currentColor)}.s{stroke:var(--a,currentColor)}
body.colour,body.icon{--a:var(--red)}
body.icon .st{background:var(--card)}
body.icon .st .m{width:56%;height:56%;background:var(--tile);color:#fff;border-radius:22%;padding:9%;--a:#ff5a4e}
body.icon .sz .t{background:var(--tile);color:#fff;border-radius:22%;padding:12%;--a:#ff5a4e}
body.icon .lu .m{background:var(--tile);color:#fff;border-radius:22%;padding:10px;--a:#ff5a4e}
.tray{display:grid;gap:16px;max-width:1240px;margin:0 auto}
.bar{display:flex;flex-wrap:wrap;gap:6px;padding:14px;border-radius:12px}
.bar span{display:flex;flex-direction:column;align-items:center;gap:6px;width:44px;padding:8px 0;border-radius:6px}
.bar span:hover{background:rgba(127,127,127,.18)}
.bar .ti{width:16px;height:16px}
.bar em{font:500 13px Inter,sans-serif;font-style:normal;opacity:.65}
.dk{background:#1c1c1c;color:#fff;--a:#ff5a4e}
.lt{background:#eef0f3;color:#1b1b1b;--a:#e5322d;border:1px solid var(--line)}
.tray p{max-width:70ch}
footer .in{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:28px;border-top:1px solid var(--line);padding-top:28px}
footer h3{margin-top:0}
footer p{font-size:15px}
@media(max-width:1100px){.pr{grid-template-columns:minmax(0,1fr)}}@media(max-width:980px){.grid{grid-template-columns:repeat(2,minmax(0,1fr))}header .in{grid-template-columns:minmax(0,1fr)}.modes{justify-self:start}footer .in{grid-template-columns:minmax(0,1fr)}}
@media(max-width:420px){.grid{gap:14px}.wm{font-size:20px}.lu .m{width:56px;height:56px}}
</style></head>
<body class="black">
<header class="band"><div class="in">
<div><h1>24 pistes de logo pour Raidtech Clipper</h1>
<p>Six familles d'idées, quatre marques chacune, tirées de ce que fait l'app : un tampon qui tourne en permanence, un raccourci, et le moment qu'on garde. Toutes sont dessinées sur une grille de 256, en noir d'abord, puis testées à 16 px.</p>
<div class="brief"><span><b>Produit</b> enregistreur de clips façon replay buffer, Windows</span><span><b>Ton</b> rapide, discret, précis</span><span><b>Clichés évités</b> manette, pellicule, simple bouton lecture</span></div></div>
<div class="modes" role="group" aria-label="Affichage des marques">
<button id="m-black" data-m="black" aria-pressed="true">Noir</button><button id="m-colour" data-m="colour" aria-pressed="false">Couleur</button><button id="m-icon" data-m="icon" aria-pressed="false">Icône</button>
</div></div></header>
<section class="band picks"><h2>Mes trois choix, en logotype</h2><div class="pr">%PICKS%</div></section>
%SECTIONS%
<section class="band"><h2>Dans la zone de notification, à 16 px</h2><div class="tray">
<p>L'app vit dans la zone de notification de Windows : c'est là qu'on la verra le plus. Les 24 marques, à leur vraie taille, sur la barre des tâches sombre et claire.</p>
<div class="bar dk">%TRAY%</div><div class="bar lt">%TRAY%</div></div></section>
<footer class="band"><div class="in">
<div><h3>Comment c'est fait</h3><p>Chaque marque est un SVG à la main (aucune police, aucun effet), sur une grille de 256 : arcs exacts, angles de 30, 45 et 60°, triangles de lecture équilatéraux. Les fichiers sont dans docs/design/logos/svg.</p></div>
<div><h3>Tests passés</h3><p>Audit SVG (angles, détails trop fins, centrage) sans alerte ; rendu regardé à 200 et 16 px. Trois pistes écartées en route : un anneau qui ressemblait au bouton marche, un camembert, et deux C emboîtés trop proches du logo Creative Commons.</p></div>
<div><h3>Limites</h3><p>Le logotype est composé en Inter Tight, pas encore dessiné. Aucune recherche d'antériorité de marque n'a été faite : à prévoir avant d'adopter une piste. Couleur proposée : noir et un rouge « rec » (#E5322D).</p></div>
</div></footer>
<script>{
const b=document.body,btns=[...document.querySelectorAll('.modes button')];
const set=m=>{b.className=m;btns.forEach(x=>x.setAttribute('aria-pressed',x.dataset.m===m));try{localStorage.setItem('rc-logo-mode',m)}catch(e){}};
btns.forEach(x=>x.addEventListener('click',()=>set(x.dataset.m)));
let s=null;try{s=localStorage.getItem('rc-logo-mode')}catch(e){}
if(s&&btns.some(x=>x.dataset.m===s))set(s);
}</script>
</body></html>
"""

if __name__ == "__main__":
    main()
