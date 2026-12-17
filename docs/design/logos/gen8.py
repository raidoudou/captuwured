"""Round 8: lockup 13 (logo 003 + CaptUwUred) in every saved palette.

Palettes: docs/design/palettes.json and docs/design/palettes-64.json (merged by id).
Writes svg8/NN-id.svg and the board index8.html.
Run: python docs/design/logos/gen8.py
"""
import json
from html import escape

import gen6
from gen2 import HERE, ann

FONT = gen6.FONT


def lockup(p, bg=True):
    m, s, a, g = p["main"], p["support"], p["accent"], p["ground"]
    logo = (f'<path d="{ann(124, 134, 58, 92, 120, 300)}" fill="{m}"/>'
            f'<path d="{ann(124, 134, 40, 48, 140, 280)}" fill="{s}"/>'
            f'<g transform="translate(9 -16)"><path d="{ann(124, 134, 58, 92, -60, 120)}" fill="{a}"/></g>')
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 340 100">'
            + (f'<rect width="340" height="100" fill="{g}"/>' if bg else "")
            + f'<g transform="translate(52 50) scale(.36) translate(-128 -128)">{logo}</g>'
            + f'<text x="100" y="63" font-family="{FONT}" font-size="38" font-weight="700" fill="{m}">'
            + f'Capt<tspan fill="{a}">UwU</tspan>red</text></svg>')


def palettes():
    six = json.loads((HERE.parent / "palettes.json").read_text(encoding="utf-8"))["palettes"]
    big = json.loads((HERE.parent / "palettes-64.json").read_text(encoding="utf-8"))["palettes"]
    out, seen = [], set()
    for p in big + [dict(q, family="Premières palettes") for q in six]:
        if p["id"] not in seen:
            seen.add(p["id"])
            out.append(p)
    return out


def card(p):
    dots = "".join(f'<i style="background:{p[k]}"></i>' for k in ("ground", "main", "support", "accent"))
    return (f'<article class="c" data-f="{escape(p["family"])}"><div class="sq">'
            f'{lockup(p, False)}</div><h3>{escape(p["name"])}<span class="dots">{dots}</span>'
            f'<small>palette {"sombre" if p.get("scheme") == "dark" else "claire"}</small></h3></article>')


def main():
    ps = palettes()
    d = HERE / "svg8"
    d.mkdir(exist_ok=True)
    for i, p in enumerate(ps, 1):
        (d / f"{i:02d}-{p['id']}.svg").write_text(lockup(p, False) + "\n", encoding="utf-8")
    fams = list(dict.fromkeys(p["family"] for p in ps))
    secs = "".join(f'<section class="fs" data-f="{escape(f)}"><h2>{escape(f)}</h2><div class="grid">'
                   + "".join(card(p) for p in ps if p["family"] == f) + "</div></section>" for f in fams)
    btns = "".join(f'<button data-f="{escape(f)}" aria-pressed="false">{escape(f)}</button>' for f in fams)
    html = TEMPLATE.replace("%N%", str(len(ps))).replace("%SECS%", secs).replace("%BTNS%", btns)
    (HERE / "index8.html").write_text(html, encoding="utf-8")
    print(f"{len(ps)} palettes, index8.html written")


TEMPLATE = """<!DOCTYPE html>
<html lang="fr"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>CaptUwUred dans toutes les palettes</title>
<link rel="preconnect" href="https://fonts.googleapis.com"><link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="https://fonts.googleapis.com/css2?family=Inter+Tight:wght@600;700&family=Inter:wght@400;500;600&display=swap" rel="stylesheet">
<style>
:root{color-scheme:light dark;--bg:light-dark(#fff,#111214);--ink:light-dark(#111,#f1f1f1);--mut:light-dark(#5c5f66,#a9acb2);--line:light-dark(#e4e5e8,#2a2c31)}
:root[data-theme=light]{color-scheme:light}:root[data-theme=dark]{color-scheme:dark}
.theme{position:sticky;top:0;z-index:2;background:var(--bg);padding:10px 0;border-bottom:1px solid var(--line)}
*{box-sizing:border-box;min-width:0}
body{margin:0;background:var(--bg);color:var(--ink);font:16px/1.55 Inter,"Segoe UI",system-ui,sans-serif}
.in{max-width:1240px;margin:0 auto;padding:clamp(24px,3.5vw,44px) max(5vw,16px)}
h1,h2,h3{font-family:"Inter Tight","Segoe UI Variable Display","Segoe UI",sans-serif;line-height:1.08;margin:0}
h1{font-size:clamp(32px,4.6vw,50px);font-weight:700;letter-spacing:-.02em}
h2{font-size:clamp(20px,2.4vw,26px);font-weight:600;margin:36px 0 14px}
h3{font-size:15px;font-weight:600}
header p{font-size:17px;max-width:68ch;margin:12px 0 0}
.bar{display:flex;flex-wrap:wrap;gap:6px;margin-top:18px}
.bar button{font:500 15px Inter,sans-serif;color:var(--ink);background:none;border:1px solid var(--line);border-radius:99px;min-height:44px;padding:0 14px;cursor:pointer}
.bar button[aria-pressed=true]{background:var(--ink);color:var(--bg);border-color:var(--ink)}
button:focus-visible{outline:2px solid #e5322d;outline-offset:2px}
.grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:20px 28px}
.c{display:flex;flex-direction:column;gap:8px}
.c h3{font-size:17px;display:flex;align-items:center;gap:10px}
.sq{border-radius:14px;padding:28px 24px;box-shadow:inset 0 0 0 1px var(--line)}
.sq svg{display:block;width:100%;height:auto}
.dots{display:flex;gap:3px}.dots i{width:14px;height:14px;border-radius:50%;box-shadow:inset 0 0 0 1px rgba(127,127,127,.4)}
.fs[hidden]{display:none}
.c small{font:500 14px Inter,sans-serif;color:var(--mut);margin-left:auto}
@media(max-width:800px){.grid{grid-template-columns:minmax(0,1fr)}}
</style></head><body><div class="in">
<header><h1>Le 13 dans les %N% palettes</h1>
<p>Le logo 003 suivi du nom CaptUwUred, UwU dans la couleur d'accent, décliné dans toutes les palettes enregistrées, sur fond transparent. Change le thème pour voir chacun sur fond clair ou sombre.</p>
<div class="bar" id="fams"><button data-f="" aria-pressed="true">Toutes</button>%BTNS%</div></header>
<div class="theme"><div class="bar" id="th" style="margin:0"><button data-t="" aria-pressed="true">Thème système</button><button data-t="light" aria-pressed="false">Clair</button><button data-t="dark" aria-pressed="false">Sombre</button></div></div>
%SECS%
<p style="margin-top:36px;color:var(--mut)">Fichiers : gen8.py écrit svg8/NN-id.svg (fond transparent) et cette page.</p>
</div>
<script>{
const bs=document.querySelectorAll('#fams button');
bs.forEach(b=>b.addEventListener('click',()=>{const f=b.dataset.f;
document.querySelectorAll('.fs').forEach(s=>s.hidden=!!f&&s.dataset.f!==f);
bs.forEach(x=>x.setAttribute('aria-pressed',x===b));}));
const r=document.documentElement,ts=document.querySelectorAll('#th button');
const setT=t=>{t?r.setAttribute('data-theme',t):r.removeAttribute('data-theme');ts.forEach(x=>x.setAttribute('aria-pressed',x.dataset.t===t));try{localStorage.setItem('rc-th8',t)}catch(e){}};
ts.forEach(b=>b.addEventListener('click',()=>setT(b.dataset.t)));
try{setT(localStorage.getItem('rc-th8')||'')}catch(e){}
}</script>
</body></html>
"""

if __name__ == "__main__":
    main()
