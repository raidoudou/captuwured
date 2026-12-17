"""Round 10: dark versions of Rose poudre, for the theme « Captuwured Sombre ».

Rose poudre (palettes-64.json) is « Captuwured Clair ». Six dark palettes
derived from it, each shown with logo-title and a small app window.
Writes svg10/NN-id.svg and the board index10.html.
Run: python docs/design/logos/gen10.py
"""
import json
import sys
from html import escape

from gen2 import HERE

sys.path.insert(0, str(HERE.parent / "logo"))
import make  # noqa: E402

LIGHT = next(p for p in json.loads((HERE.parent / "palettes-64.json").read_text(encoding="utf-8"))["palettes"]
             if p["id"] == "rose-poudre")

# name, idea, ground, main, support, accent
DARKS = [
    ("Rose poudre nuit", "L'inversion stricte : le fond prend la teinte prune du texte clair, foncée.",
     "#2A1A1D", "#FBF1F1", "#6B4A4F", "#E8818F"),
    ("Prune", "Plus profond et plus froid, l'accent éclairci pour rester vif.",
     "#1E1416", "#F5E4E6", "#5A3E43", "#EE8FA0"),
    ("Cacao rosé", "Un brun chaud presque neutre ; l'accent est celui du clair, à peine éclairci.",
     "#241B1C", "#F3E6E6", "#57474A", "#E07487"),
    ("Graphite rosé", "Un gris très légèrement rosé, proche du sombre de Windows : le rose ne vit que dans l'accent.",
     "#1C1A1B", "#FBF1F1", "#4A3F42", "#E8899A"),
    ("Prune profonde", "Le texte du clair (#40262A) devient le fond : le même brun, retourné.",
     "#40262A", "#FBF1F1", "#7A5258", "#F4A3B1"),
    ("Velours poudre", "Presque noir, l'arc reste rose poudre pâle : le plus contrasté.",
     "#161013", "#FBF1F1", "#8C5F66", "#E57A8D"),
]


def lum(h):
    c = [int(h[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    c = [v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4 for v in c]
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]


def contrast(a, b):
    x, y = sorted((lum(a), lum(b)), reverse=True)
    return round((x + 0.05) / (y + 0.05), 1)


def palette(name, idea, g, m, s, a):
    return {"name": name, "idea": idea, "ground": g, "main": m, "support": s, "accent": a,
            "contrast_main": contrast(m, g), "contrast_accent": contrast(a, g)}


def lockup(p):
    return make.title_svg(p["main"], p["accent"], f"CaptUwUred, {p['name']}", (p["main"], p["support"], p["accent"]))


def fr(x):
    return str(x).replace(".", ",")


def card(p, cls=""):
    v = f'--g:{p["ground"]};--m:{p["main"]};--s:{p["support"]};--a:{p["accent"]}'
    chips = "".join(f'<span><i style="background:{p[k]}"></i>{lbl} {p[k]}</span>'
                    for k, lbl in (("ground", "Fond"), ("main", "Principal"), ("support", "Appui"), ("accent", "Accent")))
    return (f'<article class="c {cls}" style="{v}"><div class="lk">{lockup(p)}</div>'
            f'<div class="app" aria-hidden="true"><div class="tb"><span class="mini">{lockup(p)}</span></div>'
            '<div class="bd"><nav><i class="on"></i><i></i><i></i><i></i></nav><main><b></b>'
            '<div class="cards"><i></i><i></i><i></i><i></i><i></i><i></i></div><span class="btn">Enregistrer un clip</span></main></div></div>'
            f'<h3>{escape(p["name"])}</h3><p>{escape(p.get("idea", ""))}</p><div class="chips">{chips}</div>'
            f'<p class="ct">Texte {fr(p["contrast_main"])}:1 · accent {fr(p["contrast_accent"])}:1</p></article>')


def main():
    darks = [palette(*d) for d in DARKS]
    light = dict(LIGHT, idea="Le thème clair retenu.")
    d = HERE / "svg10"
    d.mkdir(exist_ok=True)
    for i, p in enumerate(darks, 1):
        slug = p["name"].lower().replace(" ", "-").replace("é", "e")
        (d / f"{i:02d}-{slug}.svg").write_text(lockup(p), encoding="utf-8")
    html = (TEMPLATE.replace("%LIGHT%", card(light, "ref"))
            .replace("%DARKS%", "".join(card(p) for p in darks)))
    (HERE / "index10.html").write_text(html, encoding="utf-8")
    print("index10.html written")


TEMPLATE = """<!DOCTYPE html>
<html lang="fr"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Captuwured Sombre : versions sombres de Rose poudre</title>
<style>
:root{color-scheme:light dark;--pg:light-dark(#fff,#111214);--ink:light-dark(#111,#f1f1f1);--mut:light-dark(#5c5f66,#a9acb2);--line:light-dark(#e4e5e8,#2a2c31)}
*{box-sizing:border-box;min-width:0}
body{margin:0;background:var(--pg);color:var(--ink);font:19px/1.55 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif}
.in{max-width:1000px;margin:0 auto;padding:clamp(24px,3.5vw,48px) max(4vw,16px)}
h1,h2,h3{font-family:"Segoe UI Variable Display","Segoe UI",sans-serif;line-height:1.1;margin:0}
h1{font-size:clamp(34px,5vw,52px);font-weight:700}
h2{font-size:clamp(24px,3vw,32px);font-weight:600;margin:56px 0 20px}
h3{font-size:clamp(24px,2.8vw,30px);font-weight:700;margin-top:6px}
p{margin:0;color:var(--mut)}
header p{font-size:20px;max-width:62ch;margin-top:14px;color:var(--ink)}
.grid{display:grid;grid-template-columns:minmax(0,1fr);gap:64px}
.c{display:flex;flex-direction:column;gap:14px}
.c>p{font-size:19px;color:var(--ink)}
.lk{background:var(--g);border-radius:18px;padding:clamp(28px,5vw,56px);box-shadow:inset 0 0 0 1px var(--line)}
.lk svg{display:block;width:100%;height:auto}
.app{border-radius:16px;overflow:hidden;background:var(--g);color:var(--m);box-shadow:0 0 0 1px color-mix(in srgb,var(--m) 14%,transparent),0 10px 30px rgba(0,0,0,.2)}
.app .tb{height:56px;display:flex;align-items:center;padding:0 20px}
.app .mini svg{display:block;height:28px;width:auto}
.app .bd{display:grid;grid-template-columns:200px 1fr;min-height:340px}
.app nav{padding:10px 18px;display:flex;flex-direction:column;gap:16px}
.app nav i{height:14px;border-radius:7px;background:color-mix(in srgb,var(--m) 22%,transparent)}
.app nav i.on{background:color-mix(in srgb,var(--m) 50%,transparent);box-shadow:-10px 0 0 -4px var(--a)}
.app main{border-top-left-radius:14px;background:color-mix(in srgb,var(--m) 5%,var(--g));padding:22px;display:flex;flex-direction:column;gap:18px}
.app main b{display:block;width:40%;height:20px;border-radius:10px;background:color-mix(in srgb,var(--m) 70%,transparent)}
.app .cards{display:grid;grid-template-columns:repeat(3,1fr);gap:14px}
.app .cards i{aspect-ratio:16/9;border-radius:10px;background:color-mix(in srgb,var(--s) 55%,var(--g));box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--m) 8%,transparent)}
.app .btn{align-self:flex-start;background:var(--a);color:var(--g);font:600 18px "Segoe UI",sans-serif;border-radius:8px;padding:9px 20px}
.chips{display:flex;flex-wrap:wrap;gap:10px 22px;font:500 17px Consolas,monospace;color:var(--ink)}
.chips span{display:inline-flex;align-items:center;gap:8px}
.chips i{width:22px;height:22px;border-radius:50%;box-shadow:inset 0 0 0 1px rgba(127,127,127,.45)}
.ct{font-size:18px}
.ref{margin-bottom:8px}
@media(max-width:700px){.app .bd{grid-template-columns:110px 1fr}}
</style></head><body><div class="in">
<header><h1>Captuwured Sombre</h1>
<p>Rose poudre devient Captuwured Clair. Voici six versions sombres qui en dérivent, chacune avec le logo-title en trois couleurs et une petite fenêtre de l'app (barre, colonne, vignettes, bouton dans l'accent). Les contrastes sont mesurés en WCAG contre le fond.</p></header>
<h2>Captuwured Clair : Rose poudre</h2>
%LIGHT%
<h2>Six versions sombres</h2>
<div class="grid">%DARKS%</div>
<p style="margin-top:36px">Fichiers : gen10.py écrit svg10/NN-nom.svg et cette page.</p>
</div></body></html>
"""

if __name__ == "__main__":
    main()
