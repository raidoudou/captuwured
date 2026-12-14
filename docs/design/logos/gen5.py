"""Round 5: the kept mark 003 Anneau tranché in 64 palettes.

Writes docs/design/palettes-64.json (8 families x 8 palettes, roles ground /
main / support / accent, with WCAG contrast against the ground), one SVG per
palette in svg5/, and the board index5.html.
"""
import json

import gen4
from gen2 import HERE, F, G, ann, rr, n

FAMILIES = {
    "Rouges signal": [
        ("Rec", "#FFFFFF", "#111111", "#9AA0A8", "#E5322D"),
        ("Carmin", "#FFF7F5", "#2B0A0A", "#D9A8A2", "#C8102E"),
        ("Tomate", "#FFFFFF", "#1F2933", "#F4B9B2", "#FF4B3A"),
        ("Studio", "#F2F2F2", "#0A0A0A", "#BDBDBD", "#FF2E2E"),
        ("Corail", "#FFF4EF", "#3A1F1A", "#F2C4B5", "#E5482F"),
        ("Bordeaux", "#F7F1F0", "#4A0E17", "#B8858C", "#D7263D"),
        ("Rouge Fluent", "#F3F3F3", "#1B1B1B", "#C5C5C5", "#C42B1C"),
        ("Cerise", "#FFFFFF", "#2D1B2E", "#E3B5C8", "#E0245E"),
    ],
    "Nuits": [
        ("Nuit", "#16181D", "#FFFFFF", "#5B616D", "#FF5A4E"),
        ("Minuit", "#0D1117", "#E6EDF3", "#30363D", "#F85149"),
        ("Ardoise", "#1E2329", "#F5F7FA", "#4A535E", "#FF7849"),
        ("Graphite", "#202020", "#FFFFFF", "#4D4D4D", "#FF99A4"),
        ("Encre", "#0B0F1A", "#DDE3F0", "#2E3A55", "#FF3D71"),
        ("Charbon", "#141414", "#EDEDED", "#3A3A3A", "#FFB020"),
        ("Abysse", "#07131C", "#E1F2FF", "#1E3A4D", "#FF6B6B"),
        ("Velours", "#1A1020", "#F6EAF8", "#4B3352", "#FF4F8B"),
    ],
    "Bleus": [
        ("Fluent", "#EEF5FC", "#0B2545", "#60CDFF", "#005FB8"),
        ("Fluent sombre", "#202020", "#FFFFFF", "#2B3F4A", "#60CDFF"),
        ("Azur", "#FFFFFF", "#0A2540", "#A9C7E8", "#1B6EF3"),
        ("Cobalt", "#F0F4FF", "#101B3D", "#9DB2F0", "#1240E0"),
        ("Océan", "#E6F4F8", "#05324A", "#7FC4DB", "#0077B6"),
        ("Marine", "#0A1628", "#FFFFFF", "#2A4365", "#4FC3F7"),
        ("Ciel", "#F5FAFF", "#1D3557", "#BFD7EA", "#3A86FF"),
        ("Acier", "#E9EDF2", "#1F2A37", "#9AA8B8", "#2F6FED"),
    ],
    "Néons": [
        ("Néon cyan", "#0A0A12", "#F2F2F7", "#2A2A40", "#00E5FF"),
        ("Néon rose", "#0F0A14", "#FFFFFF", "#3A2547", "#FF2BD6"),
        ("Acide", "#0B0F0A", "#F0FFF0", "#2C3A2A", "#B6FF00"),
        ("Laser", "#0A0A0A", "#FFFFFF", "#333333", "#FF003C"),
        ("Synthwave", "#1A0B2E", "#FFE8F7", "#4A2A6E", "#FF6EC7"),
        ("Plasma", "#0E0B1F", "#EDE7FF", "#3B2F6B", "#7C4DFF"),
        ("Arcade", "#101010", "#FFE600", "#3D3D3D", "#FF3B3B"),
        ("Matrice", "#000F08", "#C8FFD9", "#114D2C", "#00FF6A"),
    ],
    "Braises et terres": [
        ("Braise", "#1A0E08", "#FF7A1A", "#7A3A12", "#FFD08A"),
        ("Ambre", "#FFF8EC", "#3B2414", "#E8C49A", "#C46A00"),
        ("Terre cuite", "#F6EEE8", "#3D2318", "#D7B4A0", "#C8553D"),
        ("Cuivre", "#1C1410", "#F3E3D3", "#6B4A36", "#E07A3F"),
        ("Rouille", "#F4EFEA", "#2E2A27", "#B9A79A", "#B7410E"),
        ("Sable", "#F7F1E3", "#2F2A22", "#D9C9A3", "#E4572E"),
        ("Lave", "#120807", "#FFEDE5", "#5A231C", "#FF4D00"),
        ("Cannelle", "#FBF3EE", "#4A2C21", "#D8B6A4", "#A0522D"),
    ],
    "Verts et glaciers": [
        ("Glacier", "#E8FBF6", "#0E3B43", "#7FD6C2", "#00A37A"),
        ("Menthe", "#F1FFF8", "#123524", "#A8E6C3", "#00905A"),
        ("Forêt", "#0F1A14", "#E9F5EC", "#2F4A3A", "#7BD389"),
        ("Lagon", "#E6FAF9", "#083B3B", "#86D9D3", "#008585"),
        ("Sauge", "#F3F5EF", "#2D3A2E", "#B8C4A9", "#5E8C61"),
        ("Jade", "#0B1F1A", "#E4FFF5", "#24493F", "#2EE6A6"),
        ("Olive", "#F6F4EA", "#2F3320", "#C2C39A", "#7A8B2C"),
        ("Glacier nuit", "#0C1E24", "#E6FAF7", "#24525A", "#5EF2D2"),
    ],
    "Pastels": [
        ("Lavande", "#F6F3FF", "#2B2350", "#CFC6F2", "#7B61FF"),
        ("Pêche", "#FFF3EC", "#4A2B22", "#FFD3BF", "#E0582E"),
        ("Bonbon", "#FFF0F6", "#3D1F33", "#F8C8DC", "#E8357A"),
        ("Lilas", "#F8F2FA", "#3A2742", "#DCC4E4", "#B15BD6"),
        ("Pistache", "#F4FBEA", "#2C3A1E", "#D3EBB2", "#4F8F22"),
        ("Nuage", "#F7F8FA", "#2E3440", "#D8DEE9", "#5E81AC"),
        ("Abricot", "#FFF8E7", "#3E2C14", "#FFE0A3", "#C97A00"),
        ("Rose poudre", "#FBF1F1", "#40262A", "#EBC9CB", "#D9667A"),
    ],
    "Monos et métaux": [
        ("Mono", "#FFFFFF", "#111111", "#111111", "#111111"),
        ("Mono inversé", "#111111", "#FFFFFF", "#FFFFFF", "#FFFFFF"),
        ("Zinc", "#F4F4F5", "#18181B", "#A1A1AA", "#52525B"),
        ("Argent", "#E5E7EB", "#1F2937", "#9CA3AF", "#374151"),
        ("Or", "#111111", "#F5F5F5", "#3F3F3F", "#D4AF37"),
        ("Chrome", "#0F1115", "#E8EAED", "#5F6368", "#AEB4BC"),
        ("Papier", "#F5F1E8", "#1C1C1C", "#BFB8A8", "#D62828"),
        ("Encre et or", "#0B1F3A", "#F4EDE0", "#2D4A6E", "#E2B33C"),
    ],
}


def lum(h):
    c = [int(h[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    c = [v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in c]
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]


def contrast(a, b):
    la, lb = sorted((lum(a), lum(b)), reverse=True)
    return round((la + 0.05) / (lb + 0.05), 1)


def mark(m, s, a):
    """003 Anneau tranché (gen4, composition 'Anneau tranché')."""
    return next(fn for _, name, _, fn in gen4.C if name == "Anneau tranché")(m, s, a)


def slug(name):
    import unicodedata
    return unicodedata.normalize("NFKD", name).encode("ascii", "ignore").decode().lower().replace(" ", "-")


def palettes():
    out = []
    for fam, items in FAMILIES.items():
        for name, g, m, s, a in items:
            out.append({"id": slug(name), "name": name, "family": fam, "ground": g, "main": m, "support": s,
                        "accent": a, "contrast_main": contrast(m, g), "contrast_accent": contrast(a, g),
                        "scheme": "dark" if lum(g) < 0.2 else "light"})
    return out


def main():
    ps = palettes()
    assert len(ps) == 64 and len({p["id"] for p in ps}) == 64
    (HERE.parent / "palettes-64.json").write_text(json.dumps(
        {"about": "64 palettes pour Raidtech Clipper, essayées sur le logo 003 Anneau tranché (docs/design/logos/gen5.py). "
                  "Rôles : ground (fond), main (ton principal), support (ton d'appui), accent. Contrastes WCAG mesurés "
                  "contre le fond. Base possible pour des thèmes de l'app.",
         "palettes": ps}, ensure_ascii=False, indent=1), encoding="utf-8")
    d = HERE / "svg5"
    d.mkdir(exist_ok=True)
    for i, p in enumerate(ps, 1):
        body = mark("p", "q", "r")
        for c, v in (("p", p["main"]), ("q", p["support"]), ("r", p["accent"])):
            body = body.replace(f'data-c="{c}"', f'fill="{v}"')
        (d / f"{i:02d}-{p['id']}.svg").write_text(
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">\n<title>003 Anneau tranché, {p["name"]}</title>\n'
            f'<rect width="256" height="256" fill="{p["ground"]}"/>\n{body}\n</svg>\n', encoding="utf-8")
    print(f"{len(ps)} palettes")
    return ps


if __name__ == "__main__":
    main()
