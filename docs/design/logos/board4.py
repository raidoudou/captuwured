"""Board of round 4: docs/design/logos/index4.html (96 mixes of the kept marks)."""
import json

import board2
import gen
import gen2
import gen3
import gen4

KEPT = [("01", gen.C[1][0], board2.old(1)), ("06", gen.C[6][0], board2.old(6)),
        ("20", gen.C[20][0], board2.old(20)), ("22", gen.C[22][0], board2.old(22)),
        ("T3-12", gen3.M[12][0], board2.cls(gen3.M[12][3]))]


def main():
    gen4.main()
    ms = gen4.marks()
    css = "".join(
        f".pal-{k},body.m-{k} .cur{{--bg:{bg};--p:{p};--q:{q};--r:{r};--R:{bg if k == 'mono' else r}}}"
        for k, (_, bg, p, q, r) in gen2.PALETTES.items())
    syms = "".join(f'<symbol id="s{num}" viewBox="0 0 256 256">{board2.cls(body)}</symbol>' for num, *_, body in ms)
    syms += "".join(f'<symbol id="k{i}" viewBox="0 0 256 256">{body}</symbol>' for i, (_, _, body) in enumerate(KEPT))
    data = [{"n": num, "c": combo, "t": name, "i": idea, "v": ver} for num, combo, name, idea, ver, _ in ms]
    pals = [{"k": k, "n": v[0]} for k, v in gen2.PALETTES.items()]
    kept = "".join(f'<figure class="cur"><svg class="m" viewBox="0 0 256 256"><use href="#k{i}"/></svg>'
                   f'<figcaption>{num} {name}</figcaption></figure>' for i, (num, name, _) in enumerate(KEPT))
    combos = "".join(f'<button data-f="{k}" aria-pressed="false">{v}</button>' for k, v in gen4.COMBOS.items())
    btns = "".join(f'<button id="p-{k}" data-m="{k}" aria-pressed="{str(k == "rec").lower()}">'
                   f'<i style="background:{v[4] if k != "mono" else v[2]}"></i>{v[0]}</button>'
                   for k, v in gen2.PALETTES.items())
    html = (TEMPLATE.replace("%CSS%", css).replace("%SYMS%", syms).replace("%KEPT%", kept)
            .replace("%COMBOS%", combos).replace("%BTNS%", btns)
            .replace("%DATA%", json.dumps(data, ensure_ascii=False)).replace("%PALS%", json.dumps(pals)))
    (gen2.HERE / "index4.html").write_text(html, encoding="utf-8")
    print("index4.html written")


TEMPLATE = """<!DOCTYPE html>
<html lang="fr"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Logos Raidtech Clipper, tour 4</title>
<meta name="claude:search" content="Quatrième planche de logos pour Raidtech Clipper, un enregistreur de clips de jeu pour Windows : 96 propositions qui mélangent quatre pistes retenues (anneau tampon, coupe en biais, touche, comète), chacune seule et en tuile d'application, dans six palettes. Filtres par mélange et par version, sélecteur de palette.">
<link rel="preconnect" href="https://fonts.googleapis.com"><link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="https://fonts.googleapis.com/css2?family=Inter+Tight:wght@600;700&family=Inter:wght@400;500;600&display=swap" rel="stylesheet">
<style>
:root{color-scheme:light dark;--pg:light-dark(#fff,#111214);--ink:light-dark(#111,#f1f1f1);--mut:light-dark(#5c5f66,#a9acb2);--line:light-dark(#e4e5e8,#2a2c31);--soft:light-dark(#f4f5f7,#1a1b1f)}
:root[data-theme=light]{color-scheme:light}:root[data-theme=dark]{color-scheme:dark}
*{box-sizing:border-box;min-width:0}
body{margin:0;background:var(--pg);color:var(--ink);font:16px/1.55 Inter,"Segoe UI",system-ui,sans-serif;overflow-x:clip}
%CSS%
.p{fill:var(--p)}.q{fill:var(--q)}.r{fill:var(--r)}.k{fill:var(--bg)}.R{fill:var(--R)}
.ps{stroke:var(--p)}.qs{stroke:var(--q)}.rs{stroke:var(--r)}.ks{stroke:var(--bg)}
.band{padding:clamp(24px,3.5vw,48px) max(5vw,16px)}
.in{max-width:1240px;margin:0 auto}
h1,h2,h3{font-family:"Inter Tight","Segoe UI Variable Display","Segoe UI",sans-serif;line-height:1.05;margin:0}
h1{font-size:clamp(34px,5vw,52px);font-weight:700;letter-spacing:-.02em}
h2{font-size:clamp(22px,2.6vw,28px);font-weight:600;margin:0 0 16px}
h3{font-size:16px;font-weight:600;margin:0}
p{margin:0;color:var(--mut)}
header p{font-size:17px;max-width:64ch;margin-top:14px;color:var(--ink)}
.row{display:flex;flex-wrap:wrap;gap:6px;margin-top:14px}
.row button{display:inline-flex;align-items:center;gap:8px;font:500 15px Inter,sans-serif;color:var(--ink);background:none;border:1px solid var(--line);border-radius:99px;min-height:44px;padding:0 14px;cursor:pointer}
.row button i{width:16px;height:16px;border-radius:50%;box-shadow:0 0 0 1px rgba(127,127,127,.35)}
.row button[aria-pressed=true]{background:var(--ink);color:var(--pg);border-color:var(--ink)}
button:focus-visible{outline:2px solid #e5322d;outline-offset:2px}
.lbl{font:600 14px Inter,sans-serif;margin-top:18px;color:var(--mut)}
.kept{background:var(--soft)}
.kg{display:grid;grid-template-columns:repeat(5,minmax(0,1fr));gap:14px}
.kg figure{margin:0;display:flex;flex-direction:column;gap:6px}
.kg .m{width:100%;height:auto;aspect-ratio:1;background:var(--bg);border-radius:12px;padding:16%;box-shadow:inset 0 0 0 1px var(--line)}
figcaption{font:500 14px Inter,sans-serif;color:var(--mut)}
.count{color:var(--mut);margin-bottom:14px}
.grid{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:26px 18px}
.c{display:flex;flex-direction:column;gap:10px}
.st{aspect-ratio:1;background:var(--bg);border-radius:14px;display:grid;place-items:center;box-shadow:inset 0 0 0 1px var(--line)}
.st .m{width:70%;height:70%}
.meta{display:flex;flex-wrap:wrap;gap:4px 8px;align-items:baseline}
.meta b{color:var(--mut);font-weight:600;font-family:Inter,sans-serif}
.tag{font:500 13px Inter,sans-serif;color:var(--mut);border:1px solid var(--line);border-radius:99px;padding:1px 8px}
.c p{font-size:14px;line-height:1.45}
.sw{display:grid;grid-template-columns:repeat(6,minmax(0,1fr));gap:4px}
.sw svg{width:100%;height:auto;aspect-ratio:1;background:var(--bg);border-radius:6px;padding:10%;box-shadow:inset 0 0 0 1px var(--line)}
.sm{display:flex;gap:8px;align-items:center}
.sm svg{width:26px;height:26px;padding:5px;background:var(--bg);border-radius:6px;box-shadow:inset 0 0 0 1px var(--line)}
.sm span{font:500 13px Inter,sans-serif;color:var(--mut)}
footer .in{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:28px;border-top:1px solid var(--line);padding-top:24px}
footer h3{margin-bottom:6px}footer p{font-size:15px}
@media(max-width:1000px){.grid{grid-template-columns:repeat(3,minmax(0,1fr))}.kg{grid-template-columns:repeat(3,minmax(0,1fr))}footer .in{grid-template-columns:minmax(0,1fr)}}
@media(max-width:700px){.grid{grid-template-columns:repeat(2,minmax(0,1fr))}}
</style></head>
<body class="m-rec">
<svg width="0" height="0" style="position:absolute" aria-hidden="true">%SYMS%</svg>
<header class="band"><div class="in">
<h1>96 mélanges des pistes retenues</h1>
<p>Tour 4 : 48 compositions qui croisent l'anneau tampon, la coupe en biais, la touche et la comète (six par paire, deux par trio, quatre avec les quatre), chacune seule et en tuile d'application. Six palettes, filtres par mélange.</p>
<div class="lbl">Palette</div><div class="row" id="pals">%BTNS%</div>
<div class="lbl">Mélange</div><div class="row" id="combos"><button data-f="" aria-pressed="true">Tous</button>%COMBOS%</div>
<div class="lbl">Version</div><div class="row" id="vers"><button data-v="" aria-pressed="true">Les deux</button><button data-v="Seul" aria-pressed="false">Seul</button><button data-v="Tuile" aria-pressed="false">Tuile</button></div>
</div></header>
<section class="band kept"><div class="in"><h2>Mis de côté</h2><div class="kg">%KEPT%</div></div></section>
<section class="band"><div class="in"><p class="count" id="count"></p><div class="grid" id="grid"></div></div></section>
<footer class="band"><div class="in">
<div><h3>Construction</h3><p>Chaque composition est faite des quatre pièces d'origine (anneau, coupe à 60°, touche, comète), aux mêmes proportions, avec trois tons et le fond. La tuile remappe les tons : la tuile prend le ton principal, la marque passe en couleur de fond.</p></div>
<div><h3>Fichiers</h3><p>docs/design/logos/gen4.py ; un SVG par proposition et par palette dans svg4/&lt;palette&gt;/NNN.svg. Palettes : docs/design/palettes.json.</p></div>
<div><h3>Limites</h3><p>Les compositions avec trois ou quatre pièces deviennent chargées à 16 px ; les paires tiennent mieux. Aucune recherche d'antériorité de marque n'a été faite.</p></div>
</div></footer>
<script>{
const D=%DATA%,P=%PALS%;
const b=document.body,g=document.getElementById('grid'),cnt=document.getElementById('count');
const use=(n,c)=>`<svg class="${c||'m'}" viewBox="0 0 256 256"><use href="#s${n}"/></svg>`;
const st={pal:'rec',f:'',v:''};
const card=d=>`<article class="c"><div class="st cur">${use(d.n)}</div><div class="meta"><h3><b>${String(d.n).padStart(3,'0')}</b> ${d.t}</h3><span class="tag">${d.v}</span><span class="tag">${d.c}</span></div><p>${d.i}</p><div class="sm cur">${use(d.n,'t')}<span>16 px</span></div><div class="sw">${P.map(p=>`<span class="pal-${p.k}" title="${p.n}">${use(d.n,'t')}</span>`).join('')}</div></article>`;
const draw=()=>{const L=D.filter(d=>(!st.f||d.c===st.f)&&(!st.v||d.v===st.v));g.innerHTML=L.map(card).join('');cnt.textContent=L.length+' proposition'+(L.length>1?'s':'');};
const group=(id,key,attr,after)=>{const bs=[...document.querySelectorAll('#'+id+' button')];bs.forEach(x=>x.addEventListener('click',()=>{st[key]=x.dataset[attr];bs.forEach(y=>y.setAttribute('aria-pressed',y===x));after();}));};
group('pals','pal','m',()=>{b.className='m-'+st.pal;try{localStorage.setItem('rc-logo4-pal',st.pal)}catch(e){}});
group('combos','f','f',draw);group('vers','v','v',draw);
let s=null;try{s=localStorage.getItem('rc-logo4-pal')}catch(e){}
if(s&&P.some(p=>p.k===s))document.getElementById('p-'+s).click();
draw();
}</script>
</body></html>
"""

if __name__ == "__main__":
    main()
