"""Board of round 5: docs/design/logos/index5.html (003 in 64 palettes)."""
import json

import board2
import gen4
import gen5
from gen2 import HERE


def main():
    ps = gen5.main()
    plain = board2.cls(gen5.mark("p", "q", "r"))
    tile = board2.cls(gen4.tile(next(fn for _, nm, _, fn in gen4.C if nm == "Anneau tranché")))
    fams = list(gen5.FAMILIES)
    html = (TEMPLATE.replace("%PLAIN%", plain).replace("%TILE%", tile)
            .replace("%DATA%", json.dumps(ps, ensure_ascii=False)).replace("%FAMS%", json.dumps(fams, ensure_ascii=False)))
    (HERE / "index5.html").write_text(html, encoding="utf-8")
    print("index5.html written")


TEMPLATE = """<!DOCTYPE html>
<html lang="fr"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Anneau tranché en 64 palettes</title>
<meta name="claude:search" content="Le logo Anneau tranché de Raidtech Clipper décliné dans 64 palettes de couleur, en huit familles (rouges, nuits, bleus, néons, braises, verts, pastels, monos). Chaque palette montre le logo, ses quatre couleurs et leur contraste ; en choisir une l'affiche en grand, en tuile d'application, à petite taille et sur un aperçu de fenêtre d'app.">
<link rel="preconnect" href="https://fonts.googleapis.com"><link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="https://fonts.googleapis.com/css2?family=Inter+Tight:wght@600;700&family=Inter:wght@400;500;600&display=swap" rel="stylesheet">
<style>
:root{color-scheme:light dark;--pg:light-dark(#fff,#111214);--ink:light-dark(#111,#f1f1f1);--mut:light-dark(#5c5f66,#a9acb2);--line:light-dark(#e4e5e8,#2a2c31);--soft:light-dark(#f4f5f7,#1a1b1f)}
:root[data-theme=light]{color-scheme:light}:root[data-theme=dark]{color-scheme:dark}
*{box-sizing:border-box;min-width:0}
body{margin:0;background:var(--pg);color:var(--ink);font:16px/1.55 Inter,"Segoe UI",system-ui,sans-serif;overflow-x:clip}
.p{fill:var(--p)}.q{fill:var(--q)}.r{fill:var(--r)}.k{fill:var(--bg)}.R{fill:var(--R)}
.band{padding:clamp(24px,3.5vw,48px) max(5vw,16px)}
.in{max-width:1240px;margin:0 auto}
h1,h2,h3{font-family:"Inter Tight","Segoe UI Variable Display","Segoe UI",sans-serif;line-height:1.05;margin:0}
h1{font-size:clamp(34px,5vw,52px);font-weight:700;letter-spacing:-.02em}
h2{font-size:clamp(22px,2.6vw,28px);font-weight:600;margin:0 0 16px}
h3{font-size:16px;font-weight:600;margin:0}
p{margin:0;color:var(--mut)}
header p{font-size:17px;max-width:66ch;margin-top:14px;color:var(--ink)}
.hero{background:var(--bg);color:var(--p);transition:background .2s}
.hero .in{display:grid;grid-template-columns:minmax(0,1.1fr) minmax(0,1fr);gap:clamp(20px,4vw,48px);align-items:center}
.big{width:100%;max-width:440px;aspect-ratio:1;justify-self:center}
.side{display:flex;flex-direction:column;gap:18px}
.side h2{color:var(--p);font-size:clamp(28px,3.4vw,40px);margin:0}
.side .fam{color:var(--p);opacity:.72;font-weight:600}
.chips{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:8px}
.chips div{border-radius:10px;padding:10px;font:500 13px/1.3 Consolas,monospace;box-shadow:inset 0 0 0 1px rgba(127,127,127,.35)}
.chips b{display:block;font:600 13px Inter,sans-serif;margin-bottom:2px}
.uses{display:flex;flex-wrap:wrap;gap:14px;align-items:flex-end}
.uses svg{display:block}
.ti{width:72px;height:72px}
.tb{display:flex;align-items:center;gap:10px;padding:10px 14px;border-radius:10px;font:500 13px Inter,sans-serif}
.tb svg{width:16px;height:16px}
.dk{background:#1c1c1c;color:#ddd}.lt{background:#eef0f3;color:#333}
.app{border-radius:12px;overflow:hidden;box-shadow:0 10px 30px rgba(0,0,0,.25);background:var(--bg);color:var(--p);border:1px solid color-mix(in srgb,var(--q) 60%,transparent)}
.app .bar{display:flex;align-items:center;gap:8px;padding:8px 12px;border-bottom:1px solid color-mix(in srgb,var(--q) 60%,transparent);font:600 13px Inter,sans-serif}
.app .bar svg{width:18px;height:18px}
.app .body{display:grid;grid-template-columns:90px 1fr;min-height:120px}
.app nav{padding:10px;display:flex;flex-direction:column;gap:6px;background:color-mix(in srgb,var(--q) 22%,var(--bg))}
.app nav i{height:8px;border-radius:4px;background:color-mix(in srgb,var(--p) 35%,transparent)}
.app nav i:first-child{background:var(--r)}
.app main{padding:12px;display:grid;grid-template-columns:repeat(3,1fr);gap:8px;align-content:start}
.app main i{aspect-ratio:16/9;border-radius:6px;background:color-mix(in srgb,var(--q) 55%,var(--bg))}
.app .btn{grid-column:1/-1;justify-self:start;background:var(--r);color:var(--bg);font:600 13px Inter,sans-serif;border-radius:6px;padding:6px 12px}
.copy{align-self:flex-start;font:500 15px Inter,sans-serif;min-height:44px;padding:0 18px;border-radius:99px;border:1px solid currentColor;background:none;color:var(--p);cursor:pointer}
button:focus-visible{outline:2px solid #e5322d;outline-offset:2px}
.filters{display:flex;flex-wrap:wrap;gap:6px;margin-top:16px}
.filters button{font:500 15px Inter,sans-serif;color:var(--ink);background:none;border:1px solid var(--line);border-radius:99px;min-height:44px;padding:0 14px;cursor:pointer}
.filters button[aria-pressed=true]{background:var(--ink);color:var(--pg);border-color:var(--ink)}
.fsec+.fsec{margin-top:36px}
.grid{display:grid;grid-template-columns:repeat(8,minmax(0,1fr));gap:14px}
.c{all:unset;cursor:pointer;display:flex;flex-direction:column;gap:6px;border-radius:12px}
.c:focus-visible{outline:2px solid #e5322d;outline-offset:3px}
.c .sq{aspect-ratio:1;background:var(--bg);border-radius:12px;display:grid;place-items:center;box-shadow:inset 0 0 0 1px var(--line)}
.c[aria-pressed=true] .sq{box-shadow:0 0 0 3px var(--ink)}
.c .sq svg{width:72%;height:72%}
.c h3{font-size:14px}
.dots{display:flex;gap:3px}.dots i{width:14px;height:14px;border-radius:50%;box-shadow:inset 0 0 0 1px rgba(127,127,127,.4)}
.c small{font:500 13px Inter,sans-serif;color:var(--mut)}
footer .in{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:28px;border-top:1px solid var(--line);padding-top:24px}
footer h3{margin-bottom:6px}footer p{font-size:15px}
@media(max-width:1100px){.grid{grid-template-columns:repeat(4,minmax(0,1fr))}}
@media(max-width:800px){.hero .in{grid-template-columns:minmax(0,1fr)}.chips{grid-template-columns:repeat(2,minmax(0,1fr))}footer .in{grid-template-columns:minmax(0,1fr)}}
@media(max-width:480px){.grid{grid-template-columns:repeat(2,minmax(0,1fr))}}
@media(prefers-reduced-motion:reduce){.hero{transition:none}}
</style></head>
<body>
<svg width="0" height="0" style="position:absolute" aria-hidden="true"><symbol id="mk" viewBox="0 0 256 256">%PLAIN%</symbol><symbol id="mt" viewBox="0 0 256 256">%TILE%</symbol></svg>
<header class="band"><div class="in">
<h1>L'Anneau tranché en 64 palettes</h1>
<p>Le 003 retenu, essayé dans 64 palettes rangées en huit familles. Chaque palette a quatre rôles : fond, ton principal, ton d'appui et accent. Le principal dépasse 4,5:1 sur le fond et l'accent 3:1 partout. Choisis une palette pour la voir en grand, en tuile, à 16 px et sur un aperçu de l'app.</p>
<div class="filters" id="fams"></div>
</div></header>
<section class="band hero" id="hero"><div class="in">
<svg class="big" viewBox="0 0 256 256" aria-hidden="true"><use href="#mk"/></svg>
<div class="side">
<div><div class="fam" id="hf"></div><h2 id="hn"></h2></div>
<div class="chips" id="hc"></div>
<div class="uses">
<svg class="ti" viewBox="0 0 256 256" aria-hidden="true"><use href="#mt"/></svg>
<div class="tb dk"><svg viewBox="0 0 256 256"><use href="#mt"/></svg>16 px, barre sombre</div>
<div class="tb lt"><svg viewBox="0 0 256 256"><use href="#mt"/></svg>16 px, barre claire</div>
</div>
<div class="app" aria-label="Aperçu de l'app"><div class="bar"><svg viewBox="0 0 256 256"><use href="#mk"/></svg>Raidtech Clipper</div>
<div class="body"><nav><i></i><i></i><i></i><i></i></nav><main><i></i><i></i><i></i><i></i><i></i><i></i><span class="btn">Enregistrer un clip</span></main></div></div>
<button class="copy" id="copy">Copier la palette (JSON)</button>
</div></div></section>
<section class="band"><div class="in" id="list"></div></section>
<footer class="band"><div class="in">
<div><h3>Enregistrées</h3><p>Les 64 palettes sont dans docs/design/palettes-64.json, avec leurs contrastes, à côté des six premières (palettes.json). Base prête pour des thèmes de l'app.</p></div>
<div><h3>Contrastes</h3><p>Mesurés en WCAG contre le fond. Huit accents trop clairs (Corail, Ambre, Menthe, Lagon, Pêche, Bonbon, Pistache, Abricot) ont été foncés pour atteindre 3:1.</p></div>
<div><h3>Fichiers</h3><p>gen5.py génère palettes et SVG (svg5/NN-nom.svg) ; board5.py construit cette page.</p></div>
</div></footer>
<script>{
const D=%DATA%,FAMS=%FAMS%;
const vars=p=>`--bg:${p.ground};--p:${p.main};--q:${p.support};--r:${p.accent};--R:${p.accent===p.main?p.ground:p.accent}`;
const hero=document.getElementById('hero'),list=document.getElementById('list');
let cur=D[0],fam='';
const show=p=>{cur=p;hero.style.cssText=vars(p);document.getElementById('hn').textContent=p.name;document.getElementById('hf').textContent=p.family;
document.getElementById('hc').innerHTML=[['Fond',p.ground],['Principal',p.main,p.contrast_main],['Appui',p.support],['Accent',p.accent,p.contrast_accent]].map(([l,h,c])=>`<div style="background:${h};color:${h===p.ground?p.main:p.ground}"><b>${l}</b>${h}${c?`<br>${String(c).replace('.',',')}:1`:''}</div>`).join('');
document.querySelectorAll('.c').forEach(x=>x.setAttribute('aria-pressed',x.dataset.id===p.id));try{localStorage.setItem('rc-pal64',p.id)}catch(e){}};
const card=p=>`<button class="c" data-id="${p.id}" aria-pressed="false" style="${vars(p)}"><span class="sq"><svg viewBox="0 0 256 256" aria-hidden="true"><use href="#mk"/></svg></span><h3>${p.name}</h3><span class="dots">${[p.ground,p.main,p.support,p.accent].map(h=>`<i style="background:${h}"></i>`).join('')}</span><small>Accent ${String(p.contrast_accent).replace('.',',')}:1</small></button>`;
const draw=()=>{list.innerHTML=FAMS.filter(f=>!fam||f===fam).map(f=>`<div class="fsec"><h2>${f}</h2><div class="grid">${D.filter(p=>p.family===f).map(card).join('')}</div></div>`).join('');
list.querySelectorAll('.c').forEach(x=>x.addEventListener('click',()=>{show(D.find(p=>p.id===x.dataset.id));hero.scrollIntoView({behavior:matchMedia('(prefers-reduced-motion: reduce)').matches?'auto':'smooth'})}));show(cur);};
const fb=document.getElementById('fams');
fb.innerHTML=['',...FAMS].map(f=>`<button data-f="${f}" aria-pressed="${f===''}">${f||'Toutes'}</button>`).join('');
fb.querySelectorAll('button').forEach(x=>x.addEventListener('click',()=>{fam=x.dataset.f;fb.querySelectorAll('button').forEach(y=>y.setAttribute('aria-pressed',y===x));draw();}));
const cb=document.getElementById('copy');
cb.addEventListener('click',async()=>{const t=JSON.stringify({name:cur.name,ground:cur.ground,main:cur.main,support:cur.support,accent:cur.accent},null,1);try{await navigator.clipboard.writeText(t);cb.textContent='Palette copiée'}catch(e){cb.textContent='Copie refusée par le navigateur'}setTimeout(()=>cb.textContent='Copier la palette (JSON)',1800)});
let s=null;try{s=localStorage.getItem('rc-pal64')}catch(e){}
if(s&&D.some(p=>p.id===s))cur=D.find(p=>p.id===s);
draw();
}</script>
</body></html>
"""

if __name__ == "__main__":
    main()
