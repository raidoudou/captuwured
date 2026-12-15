// Raidtech Clipper — icon proposals: chev, chevr, chevu, sort, play, pause, open.
//
// Family index (proposal #k shares a treatment across the 7 icons):
//  0 Fin (1.2)          1 Standard (1.4)      2 Gras (2)            3 Angle vif (miter)
//  4 Plat / large       5 Pointu / étroit     6 Court / petit       7 Long / grand
//  8 Plein              9 Plein arrondi      10 Contour            11 Duotone
// 12 Dans un cercle    13 Cercle duotone     14 Carré arrondi      15 Disque évidé (evenodd)
// 16 Double            17 Avec tige / piste  18 Pointe pleine      19 Barre / écran
// 20 Forme pleine taillée  21 Segments / pointillé  22 Bouts carrés épais  23 Petit caret plein
//
// chevr = chev rotated -90°, chevu = chev rotated 180° (same drawing at every index).
// play / pause are a matched pair at every index.

;(function () {
  const S = 'fill="currentColor" stroke="none"'
  const D = 'fill="currentColor" fill-opacity=".3"'
  const DS = 'fill="currentColor" fill-opacity=".3" stroke="none"'
  const rot = (a) => (v) => ({ ...v, d: '<g transform="rotate(' + a + ' 8 8)">' + v.d + '</g>' })

  // Chevron drawn pointing DOWN.
  const chev = [
    { n: 'Chevron fin', d: '<path d="M4 6l4 4 4-4"/>', w: 1.2 },
    { n: 'Chevron standard', d: '<path d="M3.5 5.75l4.5 4.5 4.5-4.5"/>' },
    { n: 'Chevron gras', d: '<path d="M4 6l4 4 4-4"/>', w: 2 },
    { n: 'Chevron angle vif', d: '<path d="M3.5 5.5l4.5 4.5 4.5-4.5"/>', w: 1.6, j: 'miter', cap: 'butt' },
    { n: 'Chevron plat', d: '<path d="M2.5 6.5L8 9.5l5.5-3"/>' },
    { n: 'Chevron pointu', d: '<path d="M5 5l3 6 3-6"/>' },
    { n: 'Chevron court', d: '<path d="M5.5 6.75l2.5 2.5 2.5-2.5"/>' },
    { n: 'Chevron long', d: '<path d="M2 5l6 6 6-6"/>' },
    { n: 'Triangle plein', d: '<path d="M3.5 5.5h9L8 10.5z" ' + S + '/>' },
    { n: 'Triangle arrondi', d: '<path d="M4.5 6.25h7L8 10.25z" fill="currentColor"/>' },
    { n: 'Triangle contour', d: '<path d="M3.5 5.5h9L8 11z"/>' },
    { n: 'Triangle duotone', d: '<path d="M3.5 5.5h9L8 11z" ' + D + '/>' },
    { n: 'Dans un cercle', d: '<circle cx="8" cy="8" r="6.5"/><path d="M5.5 7l2.5 2.5L10.5 7"/>' },
    { n: 'Cercle duotone', d: '<circle cx="8" cy="8" r="6.5" ' + DS + '/><path d="M5.5 7l2.5 2.5L10.5 7"/>', w: 1.6 },
    { n: 'Carré arrondi', d: '<rect x="1.5" y="1.5" width="13" height="13" rx="3"/><path d="M5.5 7l2.5 2.5L10.5 7"/>' },
    { n: 'Disque évidé', d: '<path fill-rule="evenodd" ' + S + ' d="M8 1.5a6.5 6.5 0 1 0 0 13a6.5 6.5 0 1 0 0-13zM5 6.5h6L8 10z"/>' },
    { n: 'Double chevron', d: '<path d="M4.5 3.75l3.5 3.5 3.5-3.5M4.5 8.75l3.5 3.5 3.5-3.5"/>' },
    { n: 'Flèche à tige', d: '<path d="M8 2.5v11M3.5 9L8 13.5 12.5 9"/>' },
    { n: 'Tige, pointe pleine', d: '<path d="M8 2.5v6"/><path d="M4 8h8l-4 5z" ' + S + '/>' },
    { n: 'Chevron et butée', d: '<path d="M4 4.5l4 4 4-4M4 11.5h8"/>' },
    { n: 'Chevron plein taillé', d: '<path d="M2.5 6L8 11.5 13.5 6 12 4.5l-4 4-4-4z" ' + S + '/>' },
    { n: 'Chevron en segments', d: '<path d="M4 6.5l3 3M12 6.5l-3 3"/>', w: 1.6 },
    { n: 'Bouts carrés épais', d: '<path d="M4.5 6.5l3.5 3.5 3.5-3.5"/>', w: 2, j: 'miter', cap: 'square' },
    { n: 'Petit caret plein', d: '<path d="M5.5 6.5h5L8 9.5z" ' + S + '/>' },
  ]

  ICONS.add('chev', chev)
  ICONS.add('chevr', chev.map(rot(-90)))
  ICONS.add('chevu', chev.map(rot(180)))

  ICONS.add('sort', [
    { n: 'Flèches fines', d: '<path d="M5 2.5v11M2.5 11l2.5 2.5L7.5 11M11 13.5v-11M8.5 5L11 2.5 13.5 5"/>', w: 1.2 },
    { n: 'Flèches standard', d: '<path d="M5 2.5v11M2.5 11l2.5 2.5L7.5 11M11 13.5v-11M8.5 5L11 2.5 13.5 5"/>' },
    { n: 'Flèches grasses', d: '<path d="M5 3v10M3 11l2 2 2-2M11 13V3M9 5l2-2 2 2"/>', w: 1.8 },
    { n: 'Flèches angle vif', d: '<path d="M5 2.5v11M2.5 11l2.5 2.5L7.5 11M11 13.5v-11M8.5 5L11 2.5 13.5 5"/>', j: 'miter', cap: 'butt' },
    { n: 'Barres décroissantes', d: '<path d="M2.5 4h11M2.5 8h7.5M2.5 12h4"/>' },
    { n: 'Barres et flèche', d: '<path d="M2 4h4M2 8h5.5M2 12h7M12.5 3v10M10.5 11l2 2 2-2"/>' },
    { n: 'Sélecteur haut/bas', d: '<path d="M5 6l3-3 3 3M5 10l3 3 3-3"/>' },
    { n: 'Grands chevrons', d: '<path d="M4 6.5l4-4 4 4M4 9.5l4 4 4-4"/>' },
    { n: 'Triangles pleins', d: '<path d="M8 2.5l3.5 4h-7zM8 13.5l-3.5-4h7z" ' + S + '/>' },
    { n: 'Triangles arrondis', d: '<path d="M8 3.5l2.5 3h-5zM8 12.5l-2.5-3h5z" fill="currentColor"/>' },
    { n: 'Triangles contour', d: '<path d="M8 2.5l3.5 4h-7zM8 13.5l-3.5-4h7z"/>' },
    { n: 'Sens actif duotone', d: '<path d="M8 2.5l3.5 4h-7z" ' + S + '/><path d="M8 13.5l-3.5-4h7z" ' + DS + '/>' },
    { n: 'Dans un cercle', d: '<circle cx="8" cy="8" r="6.5"/><path d="M5.75 6.5L8 4.25l2.25 2.25M5.75 9.5L8 11.75l2.25-2.25"/>' },
    { n: 'A vers Z', d: '<path d="M2.5 7.5l2-5 2 5M3.2 6h2.6M2.5 9h4l-4 4.5h4M11.5 2.5v11M9 11l2.5 2.5L14 11"/>', w: 1.2 },
    { n: 'Carré arrondi', d: '<rect x="1.5" y="1.5" width="13" height="13" rx="3"/><path d="M6 5v6M4.5 9.5L6 11l1.5-1.5M10 11V5M8.5 6.5L10 5l1.5 1.5"/>' },
    { n: 'Liste et double flèche', d: '<path d="M2.5 4h6M2.5 8h6M2.5 12h6M12 2.5v11M10 4.5l2-2 2 2M10 11.5l2 2 2-2"/>' },
    { n: 'Échange croisé', d: '<path d="M3 5.5h10M10.5 3l2.5 2.5L10.5 8M13 10.5H3M5.5 8L3 10.5 5.5 13"/>' },
    { n: 'Flèche et barres', d: '<path d="M4.5 2.5v11M2.5 11.5l2 2 2-2M8.5 4h5M8.5 8h3.5M8.5 12h2"/>' },
    { n: 'Pointes pleines', d: '<path d="M5 2.5v8M11 13.5v-8"/><path d="M2.5 10h5L5 13.5zM8.5 6h5L11 2.5z" ' + S + '/>' },
    { n: 'Escalier', d: '<path d="M2.5 13.5h4v-3.5h3.5V6.5h3.5V2.5"/>' },
    { n: 'Chevrons pleins taillés', d: '<path d="M3 6.5L8 1.5l5 5-1.5 1.5L8 4.5 4.5 8zM3 9.5L4.5 8 8 11.5 11.5 8 13 9.5l-5 5z" ' + S + '/>' },
    { n: 'Points et barres', d: '<circle cx="3" cy="4" r="1" ' + S + '/><circle cx="3" cy="8" r="1" ' + S + '/><circle cx="3" cy="12" r="1" ' + S + '/><path d="M6 4h7.5M6 8h5M6 12h2.5"/>' },
    { n: 'Barres épaisses carrées', d: '<path d="M3 4h10M3 8h6.5M3 12h3"/>', w: 2, j: 'miter', cap: 'butt' },
    { n: 'Petits carets', d: '<path d="M8 3.5l2.5 3h-5zM8 12.5l-2.5-3h5z" ' + S + '/>' },
  ])

  const play = [
    { n: 'Contour fin', d: '<path d="M5 3.5v9l7-4.5z"/>', w: 1.2 },
    { n: 'Contour standard', d: '<path d="M5 3v10l8-5z"/>' },
    { n: 'Contour gras', d: '<path d="M5.5 4v8l6-4z"/>', w: 2 },
    { n: 'Angle vif', d: '<path d="M4.5 3v10l8.5-5z"/>', j: 'miter' },
    { n: 'Large et bas', d: '<path d="M3.5 4.5v7L13 8z"/>' },
    { n: 'Haut et étroit', d: '<path d="M5.5 2.5v11L11.5 8z"/>' },
    { n: 'Petit', d: '<path d="M6 5v6l5-3z"/>' },
    { n: 'Grand', d: '<path d="M3.5 2v12L14 8z"/>' },
    { n: 'Plein', d: '<path d="M4.5 2.75v10.5L13 8z" ' + S + '/>' },
    { n: 'Plein arrondi', d: '<path d="M5 3.5v9L12 8z" fill="currentColor"/>' },
    { n: 'Contour serré', d: '<path d="M4.5 3.5v9l8-4.5z"/>' },
    { n: 'Duotone', d: '<path d="M4.5 3v10l8.5-5z" ' + D + '/>' },
    { n: 'Dans un cercle', d: '<circle cx="8" cy="8" r="6.5"/><path d="M6.5 5.5v5l4-2.5z" fill="currentColor"/>' },
    { n: 'Cercle duotone', d: '<circle cx="8" cy="8" r="6.5" ' + DS + '/><path d="M6.5 5.5v5l4-2.5z" fill="currentColor"/>', w: 1.6 },
    { n: 'Carré arrondi', d: '<rect x="1.5" y="1.5" width="13" height="13" rx="3"/><path d="M6.5 5.5v5l4-2.5z" fill="currentColor"/>' },
    { n: 'Disque évidé', d: '<path fill-rule="evenodd" ' + S + ' d="M8 1.5a6.5 6.5 0 1 0 0 13a6.5 6.5 0 1 0 0-13zM6.5 5v6l5-3z"/>' },
    { n: 'Double trait', d: '<path d="M4.5 3v10l8.5-5z"/><path d="M6.5 6.5v3L9 8z" ' + S + '/>' },
    { n: 'Avec piste', d: '<path d="M5 2.5v7.5l6.5-3.75zM2.5 13.5h11"/>' },
    { n: 'Plein bouts nets', d: '<path d="M5 3v10l8-5z" ' + S + '/>' },
    { n: 'Écran', d: '<rect x="1.5" y="3" width="13" height="10" rx="2"/><path d="M6.5 5.75v4.5L10.5 8z" fill="currentColor"/>' },
    { n: 'Pointe encochée', d: '<path d="M3.5 3L13.5 8l-10 5L5.5 8z" ' + S + '/>' },
    { n: 'Pointillé', d: '<path d="M5 3.5v9L12 8z" stroke-dasharray="2 1.5"/>' },
    { n: 'Angle vif épais', d: '<path d="M5 4v8l6.5-4z"/>', w: 2, j: 'miter' },
    { n: 'Petit plein', d: '<path d="M6 5v6l5-3z" ' + S + '/>' },
  ]

  const pause = [
    { n: 'Barres fines', d: '<path d="M5.5 3.5v9M10.5 3.5v9"/>', w: 1.2 },
    { n: 'Barres standard', d: '<path d="M5.5 3v10M10.5 3v10"/>' },
    { n: 'Barres grasses', d: '<path d="M5.5 4v8M10.5 4v8"/>', w: 2 },
    { n: 'Blocs angle vif', d: '<rect x="4" y="3" width="3" height="10"/><rect x="9" y="3" width="3" height="10"/>', j: 'miter' },
    { n: 'Courtes et écartées', d: '<path d="M4.5 5v6M11.5 5v6"/>' },
    { n: 'Hautes et serrées', d: '<path d="M6 2.5v11M10 2.5v11"/>' },
    { n: 'Petites', d: '<path d="M6.5 5.5v5M9.5 5.5v5"/>' },
    { n: 'Grandes', d: '<path d="M4.5 2v12M11.5 2v12"/>' },
    { n: 'Blocs pleins', d: '<rect x="4" y="3" width="3" height="10" ' + S + '/><rect x="9" y="3" width="3" height="10" ' + S + '/>' },
    { n: 'Blocs arrondis', d: '<rect x="4.5" y="3.5" width="2" height="9" rx=".5" fill="currentColor"/><rect x="9.5" y="3.5" width="2" height="9" rx=".5" fill="currentColor"/>' },
    { n: 'Blocs contour', d: '<rect x="4" y="3.5" width="2.5" height="9" rx=".5"/><rect x="9.5" y="3.5" width="2.5" height="9" rx=".5"/>' },
    { n: 'Blocs duotone', d: '<rect x="4" y="3" width="3" height="10" rx="1" ' + D + '/><rect x="9" y="3" width="3" height="10" rx="1" ' + D + '/>' },
    { n: 'Dans un cercle', d: '<circle cx="8" cy="8" r="6.5"/><path d="M6.5 5.5v5M9.5 5.5v5"/>' },
    { n: 'Cercle duotone', d: '<circle cx="8" cy="8" r="6.5" ' + DS + '/><path d="M6.5 5.5v5M9.5 5.5v5"/>', w: 1.6 },
    { n: 'Carré arrondi', d: '<rect x="1.5" y="1.5" width="13" height="13" rx="3"/><path d="M6.5 5.5v5M9.5 5.5v5"/>' },
    { n: 'Disque évidé', d: '<path fill-rule="evenodd" ' + S + ' d="M8 1.5a6.5 6.5 0 1 0 0 13a6.5 6.5 0 1 0 0-13zM5.75 5h1.5v6h-1.5zM8.75 5h1.5v6h-1.5z"/>' },
    { n: 'Double trait', d: '<rect x="4" y="3" width="3" height="10" rx="1"/><rect x="9" y="3" width="3" height="10" rx="1"/><path d="M5.5 6v4M10.5 6v4"/>' },
    { n: 'Avec piste', d: '<path d="M5.5 2.5v7.5M10.5 2.5v7.5M2.5 13.5h11"/>' },
    { n: 'Barres bouts nets', d: '<path d="M5.5 3v10M10.5 3v10"/>', w: 2.2, cap: 'butt' },
    { n: 'Écran', d: '<rect x="1.5" y="3" width="13" height="10" rx="2"/><path d="M6.75 6v4M9.25 6v4"/>' },
    { n: 'Barres en italique', d: '<path d="M5 3h2.5l-1 10H4zM10.5 3H13l-1 10H9.5z" ' + S + '/>' },
    { n: 'Pointillé', d: '<path d="M5.5 3v10M10.5 3v10" stroke-dasharray="2 1.5"/>' },
    { n: 'Bouts carrés épais', d: '<path d="M5.5 4.5v7M10.5 4.5v7"/>', w: 2, j: 'miter', cap: 'square' },
    { n: 'Petits blocs pleins', d: '<rect x="5.5" y="5" width="1.75" height="6" ' + S + '/><rect x="8.75" y="5" width="1.75" height="6" ' + S + '/>' },
  ]

  ICONS.add('play', play)
  ICONS.add('pause', pause)

  const ext = '<path d="M12.5 9v3.5a1 1 0 0 1-1 1h-8a1 1 0 0 1-1-1v-8a1 1 0 0 1 1-1H7"/><path d="M9.5 2.5h4v4M13.5 2.5L7.5 8.5"/>'

  ICONS.add('open', [
    { n: 'Sortie de cadre fine', d: ext, w: 1.2 },
    { n: 'Sortie de cadre', d: ext },
    { n: 'Sortie de cadre grasse', d: '<path d="M12.5 9.5v3h-9v-9h3"/><path d="M9.5 3h3.5v3.5M13 3L8 8"/>', w: 1.8 },
    { n: 'Sortie angle vif', d: '<path d="M12.5 9v4.5h-10v-10H7"/><path d="M9.5 2.5h4v4M13.5 2.5L7.5 8.5"/>', j: 'miter', cap: 'butt' },
    { n: 'Lecture dans cadre', d: '<rect x="2" y="2" width="12" height="12" rx="1.5"/><path d="M6.5 5.5v5l4-2.5z"/>' },
    { n: 'Porte ouverte', d: '<path d="M2.5 13.5h11M4 13.5v-11h8v11"/><path d="M4 2.5l5 1.5v9.5" fill="currentColor" fill-opacity=".3"/><circle cx="7.5" cy="8.5" r=".5" ' + S + '/>' },
    { n: 'Flèche dans fenêtre', d: '<rect x="5" y="2.5" width="8.5" height="8.5" rx="1"/><path d="M2.5 13.5l6-6M5.5 7.5h3v3"/>' },
    { n: 'Dossier ouvert', d: '<path d="M2 12.5V4a1 1 0 0 1 1-1h3l1.5 1.5H12a1 1 0 0 1 1 1V7"/><path d="M2 12.5L4 7h10.5l-2 5.5z"/>' },
    { n: 'Lecture pleine', d: '<path d="M4.5 2.75v10.5L13 8z" ' + S + '/>' },
    { n: 'Lancer l’app', d: '<rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><path d="M1.5 5.5h13M6.5 11l3.5-3.5M7 7.5h3v3"/>' },
    { n: 'Triangle contour', d: '<path d="M4 3l9 5-9 5z"/>' },
    { n: 'Fenêtre duotone', d: '<rect x="1.5" y="2.5" width="13" height="11" rx="1.5" ' + D + '/><path d="M6 10.5l4-4M7 6.5h3v3"/>' },
    { n: 'Lecture en cercle', d: '<circle cx="8" cy="8" r="6.5"/><path d="M6.5 5.5v5l4-2.5z" fill="currentColor"/>' },
    { n: 'Cercle et diagonale', d: '<circle cx="8" cy="8" r="6.5" ' + DS + '/><path d="M5.75 10.25l4.5-4.5M6.75 5.75h3.5v3.5"/>', w: 1.6 },
    { n: 'Carré et diagonale', d: '<rect x="1.5" y="1.5" width="13" height="13" rx="3"/><path d="M5.75 10.25l4.5-4.5M6.75 5.75h3.5v3.5"/>' },
    { n: 'Disque évidé', d: '<path fill-rule="evenodd" ' + S + ' d="M8 1.5a6.5 6.5 0 1 0 0 13a6.5 6.5 0 1 0 0-13zM6.5 5v6l5-3z"/>' },
    { n: 'Fenêtre détachée', d: '<path d="M4.5 4.5H3a.5.5 0 0 0-.5.5v8a.5.5 0 0 0 .5.5h8a.5.5 0 0 0 .5-.5v-1.5"/><rect x="4.5" y="2.5" width="9" height="9" rx="1"/><path d="M7.5 8.5l3-3M8 5.5h2.5V8"/>' },
    { n: 'Sortir de la boîte', d: '<path d="M5.5 6.5h-2v7h9v-7h-2M8 10V2.5M5.5 5L8 2.5 10.5 5"/>' },
    { n: 'Œil, voir', d: '<path d="M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z"/><circle cx="8" cy="8" r="2" ' + S + '/>' },
    { n: 'Écran et lecture', d: '<rect x="1.5" y="3" width="13" height="10" rx="2"/><path d="M6.5 5.75v4.5L10.5 8z" fill="currentColor"/>' },
    { n: 'Pellicule', d: '<rect x="2" y="2.5" width="12" height="11" rx="1"/><path d="M4.5 2.5v11M11.5 2.5v11M2 5.5h2.5M2 8h2.5M2 10.5h2.5M11.5 5.5H14M11.5 8H14M11.5 10.5H14"/>', w: 1.2 },
    { n: 'Clap', d: '<path d="M2.5 7h11v6a.5.5 0 0 1-.5.5H3a.5.5 0 0 1-.5-.5z"/><path d="M2.5 7L2 4.5l10.5-2L13 5zM5.5 4l1.5 2.5M8.5 3.4L10 5.9"/>' },
    { n: 'Plein écran', d: '<path d="M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10"/>', w: 1.6, j: 'miter', cap: 'square' },
    { n: 'Fichier vidéo', d: '<path d="M3.5 1.5h6l3 3v10h-9z"/><path d="M9.5 1.5v3h3"/><path d="M6.5 7.5v4l3.5-2z" ' + S + '/>' },
  ])
})()
