"""Board of round 3: docs/design/logos/index3.html (24 new marks x 6 palettes)."""
from html import escape

import board2
import gen
import gen2
import gen3

KEPT = [1, 6, 20, 22]


def main():
    gen3.main()
    css = "".join(
        f".pal-{k},body.m-{k} .cur{{--bg:{bg};--p:{p};--q:{q};--r:{r};--R:{bg if k == 'mono' else r}}}"
        for k, (_, bg, p, q, r) in gen2.PALETTES.items())
    secs = ""
    for fam in dict.fromkeys(v[1] for v in gen3.M.values()):
        cards = "".join(board2.card(f"{i:02d}", nm, idea, board2.cls(body))
                        for i, (nm, f, idea, body) in gen3.M.items() if f == fam)
        secs += f'<section class="band"><h2>{escape(fam)}</h2><div class="grid">{cards}</div></section>'
    kept = "".join(f'<figure class="pal-rec">{board2.svg(board2.old(i))}<figcaption>{i:02d} {escape(gen.C[i][0])}</figcaption></figure>'
                   for i in KEPT)
    legend = "".join(
        f'<li><span class="chips">' + "".join(f'<i style="background:{h}"></i>' for h in (bg, p, q, r)) +
        f'</span><b>{nm}</b> <code>{bg} · {p} · {q} · {r}</code></li>'
        for nm, bg, p, q, r in gen2.PALETTES.values())
    btns = "".join(f'<button id="p-{k}" data-m="{k}" aria-pressed="{str(k == "rec").lower()}">'
                   f'<i style="background:{v[4] if k != "mono" else v[2]}"></i>{v[0]}</button>'
                   for k, v in gen2.PALETTES.items())
    t = board2.TEMPLATE
    t = t.replace("<title>Logos Raidtech Clipper, tour 2</title>", "<title>Logos Raidtech Clipper, tour 3</title>")
    t = t.replace(t[t.index('<meta name="claude:search"'):t.index('<link rel="preconnect"')],
                  '<meta name="claude:search" content="Troisième planche de logos pour Raidtech Clipper, un enregistreur de clips de jeu pour Windows : 24 nouvelles marques riches en trois tons (cassette, diaphragme, écran CRT, croix directionnelle, gemme, radar, cube, turbine…), chacune montrée en grand, à 32 et 16 px, et dans six palettes de couleur ; un sélecteur change la palette principale.">\n')
    t = t.replace("<h1>24 logos plus riches, en six palettes</h1>", "<h1>24 nouvelles pistes, en six palettes</h1>")
    head_p = t[t.index("<p>Tour 2,"):t.index("</p>", t.index("<p>Tour 2,")) + 4]
    t = t.replace(head_p, "<p>Tour 3 : 24 idées neuves, sans lien avec les quatre pistes mises de côté. Six familles (le temps, les lettres, la capture, le jeu, le signal, la forme), trois tons par marque, chacune déclinée dans les six palettes enregistrées. Le sélecteur change la palette des grands visuels et des petites tailles.</p>")
    kept_sec = t[t.index('<section class="band kept">'):t.index("%SECTIONS%")]
    t = t.replace(kept_sec, "")
    t = t.replace('<section class="band legend"><h2>Les six palettes</h2>',
                  '<section class="band kept"><h2>Mis de côté</h2><div class="sw4">%KEPT%</div></section>'
                  '<section class="band legend"><h2>Les six palettes</h2><p class="lp">Enregistrées dans docs/design/palettes.json, pour servir plus tard de thèmes à l\'app.</p>')
    t = t.replace("</style>", ".sw4{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:16px;max-width:1240px;margin:0 auto}"
                  ".sw4 figure{margin:0;display:flex;flex-direction:column;gap:8px}"
                  ".sw4 .m{width:100%;height:auto;aspect-ratio:1;background:var(--bg);border-radius:12px;padding:18%;box-shadow:inset 0 0 0 1px var(--line)}"
                  ".lp{max-width:1240px;margin:-8px auto 18px}"
                  "@media(max-width:700px){.sw4{grid-template-columns:repeat(2,minmax(0,1fr))}}</style>")
    t = t.replace("Une marque par palette dans docs/design/logos/svg2/&lt;palette&gt;/, générées par gen2.py.",
                  "Une marque par palette dans docs/design/logos/svg3/&lt;palette&gt;/, générées par gen3.py.")
    t = t.replace("Audit SVG passé ; les seules alertes restantes sont attendues (bords des segments radiaux, réserves volontaires couleur fond).",
                  "Audit SVG passé ; les alertes restantes sont attendues (pales et rayons en rotation, réserves volontaires couleur fond).")
    html = (t.replace("%CSS%", css).replace("%SECTIONS%", secs).replace("%KEPT%", kept)
            .replace("%LEGEND%", legend).replace("%BTNS%", btns))
    (gen2.HERE / "index3.html").write_text(html, encoding="utf-8")
    print("index3.html written")


if __name__ == "__main__":
    main()
