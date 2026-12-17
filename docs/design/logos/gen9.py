"""Round 9: logo-title (docs/design/logo/make.py, title_svg) in every saved palette.

Like round 8 (same large board, each card on its palette's ground), but with the
lockup the app uses: the mark in one colour (main), the name in main with
« UwU » in the accent.
Writes svg9/NN-id.svg and the board index9.html.
Run: python docs/design/logos/gen9.py
"""
import sys
from html import escape

import gen8
from gen2 import HERE

sys.path.insert(0, str(HERE.parent / "logo"))
import make  # noqa: E402


def lockup(p, bg=False):
    return make.title_svg(p["main"], p["accent"], f"CaptUwUred, palette {p['name']}",
                          (p["main"], p["support"], p["accent"]))


def card(p):
    """gen8's card, on the palette's own ground."""
    return gen8.card(p).replace('<div class="sq">', f'<div class="sq" style="background:{p["ground"]}">', 1)


def main():
    gen8.lockup = lockup
    ps = gen8.palettes()
    d = HERE / "svg9"
    d.mkdir(exist_ok=True)
    for i, p in enumerate(ps, 1):
        (d / f"{i:02d}-{p['id']}.svg").write_text(lockup(p), encoding="utf-8")
    fams = list(dict.fromkeys(p["family"] for p in ps))
    secs = "".join(f'<section class="fs" data-f="{escape(f)}"><h2>{escape(f)}</h2><div class="grid">'
                   + "".join(card(p) for p in ps if p["family"] == f) + "</div></section>" for f in fams)
    btns = "".join(f'<button data-f="{escape(f)}" aria-pressed="false">{escape(f)}</button>' for f in fams)
    html = (gen8.TEMPLATE
            .replace("<title>CaptUwUred dans toutes les palettes</title>", "<title>logo-title dans toutes les palettes</title>")
            .replace("Le 13 dans les %N% palettes", "logo-title dans les %N% palettes")
            .replace("Le logo 003 suivi du nom CaptUwUred, UwU dans la couleur d'accent,",
                     "Le logo-title de l'app (logo 003 aux trois couleurs de la palette, puis CaptUwUred, UwU dans la couleur d'accent),")
            .replace("gen8.py écrit svg8/NN-id.svg", "gen9.py écrit svg9/NN-id.svg")
            .replace("rc-th8", "rc-th9")
            .replace(", sur fond transparent. Change le thème pour voir chacun sur fond clair ou sombre.",
                     ", chacun sur le fond de sa palette.")
            .replace("%N%", str(len(ps))).replace("%SECS%", secs).replace("%BTNS%", btns))
    (HERE / "index9.html").write_text(html, encoding="utf-8")
    print(f"{len(ps)} palettes, index9.html written")


if __name__ == "__main__":
    main()
