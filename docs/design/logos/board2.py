"""Board of round 2: docs/design/logos/index2.html (24 richer marks x 6 palettes)."""
from html import escape
from pathlib import Path

import gen
import gen2

HERE = Path(__file__).parent
KEPT = [1, 6, 20, 22]


def cls(body):
    for c in "pqrkR":
        body = body.replace(f'data-c="{c}"', f'class="{c}"').replace(f'data-s="{c}"', f'class="{c}s"')
    return body


def old(i):
    b = gen.C[i][3]
    b = b.replace('class="a" fill="#111111"', 'class="r"').replace('class="s"', 'class="rs"')
    return b.replace('fill="#111111"', 'class="p"').replace('stroke="#111111"', 'class="ps"')


def svg(body, c="m"):
    return f'<svg class="{c}" viewBox="0 0 256 256" aria-hidden="true">{body}</svg>'


def swatches(body):
    return '<div class="sw">' + "".join(
        f'<figure class="pal-{k}">{svg(body)}<figcaption>{v[0]}</figcaption></figure>'
        for k, v in gen2.PALETTES.items()) + "</div>"


def card(num, name, idea, body, tag=""):
    sizes = "".join(f'<span class="sz cur" style="--s:{s}px">{svg(body, "t")}<em>{s}</em></span>' for s in (32, 16))
    return (f'<article class="c" id="logo-{num}"><div class="st cur">{svg(body)}</div>'
            f'<div class="tx"><h3><b>{num}</b> {escape(name)}{tag}</h3><p>{escape(idea)}</p>'
            f'<div class="sizes">{sizes}</div></div>{swatches(body)}</article>')


def main():
    gen2.main()
    css = "".join(
        f".pal-{k},body.m-{k} .cur{{--bg:{bg};--p:{p};--q:{q};--r:{r};--R:{bg if k == 'mono' else r}}}"
        for k, (_, bg, p, q, r) in gen2.PALETTES.items())
    kept = "".join(card(f"{i:02d}", gen.C[i][0], gen.C[i][2], old(i)) for i in KEPT)
    secs = ""
    for base in dict.fromkeys(v[1] for v in gen2.M.values()):
        cards = "".join(card(f"{i:02d}", nm, idea, cls(body)) for i, (nm, b, idea, body) in gen2.M.items() if b == base)
        secs += f'<section class="band"><h2>Autour de {escape(base)}</h2><div class="grid">{cards}</div></section>'
    legend = "".join(
        f'<li><span class="chips">' + "".join(f'<i style="background:{h}"></i>' for h in (bg, p, q, r)) +
        f'</span><b>{nm}</b> <code>{bg} · {p} · {q} · {r}</code></li>'
        for nm, bg, p, q, r in gen2.PALETTES.values())
    btns = "".join(f'<button id="p-{k}" data-m="{k}" aria-pressed="{str(k == "rec").lower()}">'
                   f'<i style="background:{v[4] if k != "mono" else v[2]}"></i>{v[0]}</button>'
                   for k, v in gen2.PALETTES.items())
    html = (TEMPLATE.replace("%CSS%", css).replace("%KEPT%", kept).replace("%SECTIONS%", secs)
            .replace("%LEGEND%", legend).replace("%BTNS%", btns))
    (HERE / "index2.html").write_text(html, encoding="utf-8")
    print("index2.html written")


TEMPLATE = """<!DOCTYPE html>
<html lang="fr"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Logos Raidtech Clipper, tour 2</title>
<meta name="claude:search" content="Deuxième planche de logos pour Raidtech Clipper, un enregistreur de clips de jeu pour Windows : 24 marques plus riches, six autour de chacune des quatre pistes retenues (anneau tampon, coupe en biais, touche, comète). Chaque marque est montrée en grand, à 32 et 16 px, et dans six palettes de couleur ; un sélecteur change la palette principale.">
<link rel="preconnect" href="https://fonts.googleapis.com"><link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="https://fonts.googleapis.com/css2?family=Inter+Tight:wght@600;700&family=Inter:wght@400;500;600&display=swap" rel="stylesheet">
<style>
:root{color-scheme:light dark;--pg:light-dark(#fff,#111214);--ink:light-dark(#111,#f1f1f1);--mut:light-dark(#5c5f66,#a9acb2);--line:light-dark(#e4e5e8,#2a2c31)}
:root[data-theme=light]{color-scheme:light}:root[data-theme=dark]{color-scheme:dark}
*{box-sizing:border-box;min-width:0}
body{margin:0;background:var(--pg);color:var(--ink);font:16px/1.55 Inter,"Segoe UI",system-ui,sans-serif;overflow-x:clip}
%CSS%
.p{fill:var(--p)}.q{fill:var(--q)}.r{fill:var(--r)}.k{fill:var(--bg)}.R{fill:var(--R)}
.ps{stroke:var(--p)}.qs{stroke:var(--q)}.rs{stroke:var(--r)}
.band{padding:clamp(28px,4vw,56px) max(5vw,16px)}
.in{max-width:1240px;margin:0 auto}
h1,h2,h3{font-family:"Inter Tight","Segoe UI Variable Display","Segoe UI",sans-serif;line-height:1.05;margin:0}
h1{font-size:clamp(34px,5vw,52px);font-weight:700;letter-spacing:-.02em;max-width:18ch}
h2{font-size:clamp(24px,3vw,32px);font-weight:600;max-width:1240px;margin:0 auto 20px}
h3{font-size:18px;font-weight:600;margin:0 0 4px}
h3 b{color:var(--mut);font-weight:600}
p{margin:0;color:var(--mut)}
header p{font-size:17px;max-width:64ch;margin-top:16px;color:var(--ink)}
.bar{display:flex;flex-wrap:wrap;gap:6px;margin-top:24px}
.bar button{display:inline-flex;align-items:center;gap:8px;font:500 15px Inter,sans-serif;color:var(--ink);background:none;border:1px solid var(--line);border-radius:99px;min-height:44px;padding:0 16px 0 12px;cursor:pointer}
.bar button i{width:16px;height:16px;border-radius:50%;box-shadow:0 0 0 1px rgba(127,127,127,.35)}
.bar button[aria-pressed=true]{background:var(--ink);color:var(--pg);border-color:var(--ink)}
button:focus-visible{outline:2px solid #e5322d;outline-offset:2px}
.kept{background:light-dark(#f4f5f7,#1a1b1f)}
.grid{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:28px 20px;max-width:1240px;margin:0 auto}
.kept .grid{grid-template-columns:repeat(4,minmax(0,1fr))}
.c{display:flex;flex-direction:column;gap:12px}
.st{aspect-ratio:1;background:var(--bg);border-radius:14px;display:grid;place-items:center;box-shadow:inset 0 0 0 1px var(--line)}
.st .m{width:64%;height:64%}
.tx p{font-size:15px}
.sizes{display:flex;align-items:flex-end;gap:10px;margin-top:10px}
.sz{display:flex;flex-direction:column;align-items:center;gap:4px}
.sz .t{width:calc(var(--s) + 10px);height:calc(var(--s) + 10px);padding:5px;background:var(--bg);border-radius:6px;box-shadow:inset 0 0 0 1px var(--line)}
.sz em,figcaption{font:500 13px Inter,sans-serif;color:var(--mut);font-style:normal}
.sw{display:grid;grid-template-columns:repeat(6,minmax(0,1fr));gap:6px;margin:0}
.sw figure{margin:0;display:flex;flex-direction:column;align-items:center;gap:4px}
.sw .m{width:100%;aspect-ratio:1;height:auto;background:var(--bg);border-radius:8px;padding:12%;box-shadow:inset 0 0 0 1px var(--line)}
.legend ul{list-style:none;padding:0;margin:0 auto;max-width:1240px;display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:14px 24px}
.legend li{display:flex;flex-wrap:wrap;align-items:center;gap:6px 10px}
.chips{display:flex}.chips i{width:26px;height:26px;border-radius:50%;margin-right:-6px;box-shadow:0 0 0 2px var(--pg)}
code{font:13px/1.4 Consolas,monospace;color:var(--mut);overflow-wrap:anywhere;width:100%}
footer .in{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:28px;border-top:1px solid var(--line);padding-top:28px}
footer h3{margin-bottom:6px}footer p{font-size:15px}
@media(max-width:1300px){.kept .grid{grid-template-columns:repeat(2,minmax(0,1fr))}}@media(max-width:1000px){.grid{grid-template-columns:repeat(2,minmax(0,1fr))}.legend ul,footer .in{grid-template-columns:minmax(0,1fr)}}
@media(max-width:560px){.grid,.kept .grid{grid-template-columns:minmax(0,1fr)}}
</style></head>
<body class="m-rec">
<header class="band"><div class="in">
<h1>24 logos plus riches, en six palettes</h1>
<p>Tour 2, construit sur les quatre pistes retenues : l'anneau tampon (01), la coupe en biais (06), la touche (20) et la comète (22). Six variantes pour chacune, avec plus de couches, trois tons et du volume. Chaque marque est déclinée dans les six palettes. Le sélecteur change la palette des grands visuels et des petites tailles.</p>
<div class="bar" role="group" aria-label="Palette principale">%BTNS%</div>
</div></header>
<section class="band kept"><h2>Les quatre retenus, dans les six palettes</h2><div class="grid">%KEPT%</div></section>
%SECTIONS%
<section class="band legend"><h2>Les six palettes</h2><ul>%LEGEND%</ul></section>
<footer class="band"><div class="in">
<div><h3>Les tons</h3><p>Chaque marque utilise un ton principal, un ton d'appui et un accent, plus le fond pour les réserves. En Mono, l'accent posé sur le ton principal devient une réserve, pour que le voyant reste visible.</p></div>
<div><h3>Tests</h3><p>Audit SVG passé ; les seules alertes restantes sont attendues (bords des segments radiaux, réserves volontaires couleur fond). Rendus regardés dans les six palettes, à 240 et 16 px.</p></div>
<div><h3>Fichiers</h3><p>Une marque par palette dans docs/design/logos/svg2/&lt;palette&gt;/, générées par gen2.py. Aucune recherche d'antériorité de marque n'a été faite.</p></div>
</div></footer>
<script>{
const b=document.body,btns=[...document.querySelectorAll('.bar button')];
const set=m=>{b.className='m-'+m;btns.forEach(x=>x.setAttribute('aria-pressed',x.dataset.m===m));try{localStorage.setItem('rc-logo2-pal',m)}catch(e){}};
btns.forEach(x=>x.addEventListener('click',()=>set(x.dataset.m)));
let s=null;try{s=localStorage.getItem('rc-logo2-pal')}catch(e){}
if(s&&btns.some(x=>x.dataset.m===s))set(s);
}</script>
</body></html>
"""

if __name__ == "__main__":
    main()
