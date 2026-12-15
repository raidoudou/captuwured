// Media icons: clip, cam, folder, tiles, list, details, search. 24 proposals each.
//
// Style index (same for every icon in this file, so a whole column can be picked as one style):
//   01–04  Contour 1.4, coins arrondis      (dessins A, B, C, D)
//   05–08  Contour fin 1.1                  (dessins E, F, A, B)
//   09–12  Contour gras 1.8                 (dessins C, D, E, F)
//   13–16  Plein (aplats, découpes evenodd) (dessins A, B, C, D)
//   17–20  Duotone (contour 1.4 + fond .3)  (dessins E, F, A, B)
//   21–24  Net : angles vifs (miter), bouts droits, géométrique (dessins C, D, E, F)
// So each of the six drawings (A–F) of an icon appears in four different treatments.
// View modes share the same letters:
//   A = simple, B = cadré, C = riche (mosaïque / vignettes / en-tête), D = dense,
//   E = forme alternative (image / puces rondes / icône + colonnes), F = géométrique (ronds / pilules).
(function () {
  const S = ' fill="currentColor" stroke="none"'
  const O = ' fill="currentColor" fill-opacity=".3"'
  const ON = O + ' stroke="none"'
  const T = 1.1, B = 1.8, M = { j: 'miter', cap: 'butt' }
  const grid3 = (size, rx, extra) => {
    let s = ''
    for (const y of [1.5, 6.5, 11.5]) for (const x of [1.5, 6.5, 11.5])
      s += `<rect x="${x}" y="${y}" width="${size}" height="${size}" rx="${rx}"${extra || ''}/>`
    return s
  }

  // ───────────────────────── clip ─────────────────────────
  // A cadre + lecture · B pellicule · C clap · D cadre + frise · E bulle lecture · F caméscope
  const clipA = '<rect x="1.5" y="3.5" width="13" height="9" rx="1.5"/>'
  const clipB = '<rect x="2.5" y="1.5" width="11" height="13" rx="1.5"/><path d="M5.5 1.5v13M10.5 1.5v13M2.5 5h3M2.5 8h3M2.5 11h3M10.5 5h3M10.5 8h3M10.5 11h3"/>'
  const clipC = '<rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><path d="M1.5 6.5h13M5.5 2.5l-1.5 4M9.5 2.5l-1.5 4M13.5 2.5l-1.5 4"/>'
  const clipF = '<rect x="1.5" y="4.5" width="9" height="7" rx="1.5"/><path d="M10.5 7l4-2v6l-4-2"/>'
  ICONS.add('clip', [
    { n: 'Cadre + lecture', d: clipA + '<path d="M6.5 6.2v3.6L9.6 8z"/>' },
    { n: 'Pellicule', d: clipB },
    { n: 'Clap', d: clipC },
    { n: 'Cadre + frise', d: '<rect x="1.5" y="2.5" width="13" height="8" rx="1.5"/><path d="M7 5v3l2.5-1.5z"/><path d="M1.5 13.5h13"/><circle cx="5.5" cy="13.5" r="1.3" fill="currentColor"/>' },
    { n: 'Bulle lecture fine', w: T, d: '<circle cx="8" cy="8" r="6.5"/><path d="M6.5 5.4v5.2L10.6 8z"/>' },
    { n: 'Caméscope fin', w: T, d: clipF },
    { n: 'Écran 16:9 fin', w: T, d: '<rect x="1.5" y="3.5" width="13" height="9" rx="1.5"/><path d="M6.5 6v4l3.5-2z"/>' },
    { n: 'Pellicule couchée', w: T, d: '<rect x="1.5" y="3.5" width="13" height="9" rx="1.5"/><path d="M1.5 6h13M1.5 10h13M4.5 3.5V6M8 3.5V6M11.5 3.5V6M4.5 10v2.5M8 10v2.5M11.5 10v2.5"/>' },
    { n: 'Clap gras', w: B, d: '<rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><path d="M1.5 6.5h13M6.5 2.5L5 6.5M11 2.5L9.5 6.5"/>' },
    { n: 'Lecteur + progression', w: B, d: '<rect x="1.5" y="1.5" width="13" height="9" rx="1.5"/><path d="M6.8 4.4v3.2L9.4 6z"' + S + '/><path d="M2 14h4"/><path d="M8.5 14h5.5" stroke-opacity=".35"/>' },
    { n: 'Bulle lecture grasse', w: B, d: '<circle cx="8" cy="8" r="6"/><path d="M6.6 5.6v4.8L10.4 8z"' + S + '/>' },
    { n: 'Caméscope gras', w: B, d: '<rect x="1.5" y="4.5" width="8.5" height="7" rx="1.5"/><path d="M10 7.2l4.5-2.2v6L10 8.8z"/>' },
    { n: 'Cadre plein', d: '<path fill-rule="evenodd" d="M2.5 3h11A1.5 1.5 0 0 1 15 4.5v7a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 1 11.5v-7A1.5 1.5 0 0 1 2.5 3zM6.5 5.8v4.4L10.2 8z"' + S + '/>' },
    { n: 'Pellicule pleine', d: '<path fill-rule="evenodd" d="M3.5 1h9A1.5 1.5 0 0 1 14 2.5v11a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 13.5v-11A1.5 1.5 0 0 1 3.5 1zM5.5 2.5h5v5h-5zM5.5 8.5h5v5h-5zM3.1 2.7h1.3v1.6H3.1zM3.1 5.7h1.3v1.6H3.1zM3.1 8.7h1.3v1.6H3.1zM3.1 11.7h1.3v1.6H3.1zM11.6 2.7h1.3v1.6h-1.3zM11.6 5.7h1.3v1.6h-1.3zM11.6 8.7h1.3v1.6h-1.3zM11.6 11.7h1.3v1.6h-1.3z"' + S + '/>' },
    { n: 'Clap plein', d: '<path fill-rule="evenodd" d="M1 3a1.5 1.5 0 0 1 1.5-1.5h11A1.5 1.5 0 0 1 15 3v3H1zM5 1.5h2L5.5 6h-2zM10 1.5h2L10.5 6h-2z"' + S + '/><path d="M1 7h14v6a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 1 13z"' + S + '/>' },
    { n: 'Lecteur plein', d: '<path fill-rule="evenodd" d="M2.5 1.5h11A1.5 1.5 0 0 1 15 3v6a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 1 9V3a1.5 1.5 0 0 1 1.5-1.5zM6.8 3.8v4.4L10.3 6z"' + S + '/><rect x="1" y="12.75" width="14" height="1.5" rx=".75"' + S + ' fill-opacity=".35"/><rect x="1" y="12.75" width="6" height="1.5" rx=".75"' + S + '/><circle cx="7" cy="13.5" r="1.8"' + S + '/>' },
    { n: 'Bulle duotone', d: '<circle cx="8" cy="8" r="6.5"' + O + '/><path d="M6.5 5.6v4.8L10.4 8z" fill="currentColor"/>' },
    { n: 'Caméscope duotone', d: '<rect x="1.5" y="4.5" width="9" height="7" rx="1.5"' + O + '/><path d="M10.5 7l4-2v6l-4-2"/>' },
    { n: 'Cadre duotone', d: '<rect x="1.5" y="3.5" width="13" height="9" rx="1.5"' + O + '/><path d="M6.6 6.2v3.6L9.6 8z" fill="currentColor"/>' },
    { n: 'Pellicule duotone', d: '<path d="M4 1.5h1.5v13H4A1.5 1.5 0 0 1 2.5 13V3A1.5 1.5 0 0 1 4 1.5zM12 1.5h-1.5v13H12a1.5 1.5 0 0 0 1.5-1.5V3A1.5 1.5 0 0 0 12 1.5z"' + ON + '/><rect x="2.5" y="1.5" width="11" height="13" rx="1.5"/><path d="M5.5 1.5v13M10.5 1.5v13M5.5 8h5"/>' },
    { n: 'Clap net', ...M, d: '<path d="M1.5 2.5h13v11h-13zM1.5 6.5h13M5.5 2.5L4 6.5M9.5 2.5L8 6.5M13.5 2.5L12 6.5"/>' },
    { n: 'Frise nette', ...M, d: '<path d="M1.5 2.5h13v8h-13z"/><path d="M6.5 4.5v4l3.5-2z"/><path d="M1.5 13.5h13M5.5 12v3"/>' },
    { n: 'Carré lecture', ...M, d: '<path d="M1.5 1.5h13v13h-13z"/><path d="M6 5v6l5-3z"/>' },
    { n: 'Caméscope net', ...M, d: '<path d="M1.5 4.5h9v7h-9zM10.5 7l4-2.5v7l-4-2.5"/>' },
  ])

  // ───────────────────────── cam ─────────────────────────
  // A boîtier photo · B coins de visée · C écran + sélection · D polaroïd · E diaphragme · F photos empilées
  const camBody = 'M1.5 6A1.5 1.5 0 0 1 3 4.5h1.8L6 2.5h4l1.2 2H13A1.5 1.5 0 0 1 14.5 6v6a1.5 1.5 0 0 1-1.5 1.5H3A1.5 1.5 0 0 1 1.5 12z'
  const camA = '<path d="' + camBody + '"/><circle cx="8" cy="8.8" r="2.5"/>'
  const corners = 'M1.5 5V3a1.5 1.5 0 0 1 1.5-1.5h2M11 1.5h2A1.5 1.5 0 0 1 14.5 3v2M14.5 11v2a1.5 1.5 0 0 1-1.5 1.5h-2M5 14.5H3A1.5 1.5 0 0 1 1.5 13v-2'
  const camB = '<path d="' + corners + '"/><circle cx="8" cy="8" r="2.5"/>'
  const camC = '<rect x="1.5" y="2.5" width="13" height="9" rx="1.5"/><path d="M5.5 14.5h5M8 11.5v3M4.5 6.5V5h1.5M11.5 8v1.5H10"/>'
  const camD = '<rect x="2.5" y="1.5" width="11" height="13" rx="1.5"/><rect x="4.5" y="3.5" width="7" height="7" rx=".5"/>'
  const blades = 'M9.5 5.4H14M11 8l2.2 3.9M9.5 10.6l-2.2 3.9M6.5 10.6H2M5 8L2.8 4.1M6.5 5.4l2.2-3.9'
  const camE = '<circle cx="8" cy="8" r="6.5"/><path d="' + blades + '"/>'
  const camF = '<path d="M4.5 2.5h8.5a1.5 1.5 0 0 1 1.5 1.5v7"/><rect x="1.5" y="4.5" width="10" height="9" rx="1.5"/><path d="M1.8 12.3L5 9.3l2.5 2.2 1.5-1.2 2.3 2"/><circle cx="8.3" cy="7.3" r=".9"/>'
  ICONS.add('cam', [
    { n: 'Boîtier photo', d: camA },
    { n: 'Coins de visée', d: camB },
    { n: 'Écran + sélection', d: camC },
    { n: 'Polaroïd', d: camD },
    { n: 'Diaphragme fin', w: T, d: camE },
    { n: 'Photos empilées fines', w: T, d: camF },
    { n: 'Boîtier fin', w: T, d: camA + '<path d="M11.8 6.8h.01"/>' },
    { n: 'Visée fine + point', w: T, d: '<path d="' + corners + '"/><circle cx="8" cy="8" r="1.2" fill="currentColor"/>' },
    { n: 'Écran sélection gras', w: B, d: '<rect x="1.5" y="2" width="13" height="9.5" rx="1.5"/><path d="M5.5 14.5h5M5 7V5.5h1.5M11 7v1.5H9.5"/>' },
    { n: 'Polaroïd gras', w: B, d: '<rect x="2.5" y="1.5" width="11" height="13" rx="1.5"/><path d="M2.5 10.5h11"/>' },
    { n: 'Objectif gras', w: B, d: '<circle cx="8" cy="8" r="6"/><circle cx="8" cy="8" r="2.5"/>' },
    { n: 'Photos empilées grasses', w: B, d: '<path d="M4.5 2h8.5a1.5 1.5 0 0 1 1.5 1.5v7.5"/><rect x="1.5" y="4.5" width="10" height="9.5" rx="1.5"/><path d="M1.8 12.5l3.2-3 3 2.5 1.2-1"/>' },
    { n: 'Boîtier plein', d: '<path fill-rule="evenodd" d="M1 6a2 2 0 0 1 2-2h1.6L5.8 2h4.4l1.2 2H13a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H3a2 2 0 0 1-2-2zM5 8.8a3 3 0 1 0 6 0a3 3 0 1 0-6 0zM6.6 8.8a1.4 1.4 0 1 0 2.8 0a1.4 1.4 0 1 0-2.8 0z"' + S + '/>' },
    { n: 'Visée + pastille', d: '<path d="' + corners + '" stroke-width="1.8"/><circle cx="8" cy="8" r="3"' + S + '/>' },
    { n: 'Écran plein', d: '<path fill-rule="evenodd" d="M2.5 2h11A1.5 1.5 0 0 1 15 3.5v7a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 1 10.5v-7A1.5 1.5 0 0 1 2.5 2zM3.5 4h9v6h-9zM5 5.5h6v3H5z"' + S + '/><path d="M5.5 14.5h5"/>' },
    { n: 'Polaroïd plein', d: '<path fill-rule="evenodd" d="M3.5 1h9A1.5 1.5 0 0 1 14 2.5v11a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 13.5v-11A1.5 1.5 0 0 1 3.5 1zM4 3h8v7.5H4z"' + S + '/><path d="M4 10.5l2.8-3 2 2 1.2-1.2 2 2.2z"' + S + '/>' },
    { n: 'Diaphragme duotone', d: '<circle cx="8" cy="8" r="6.5"' + O + '/><path d="' + blades + '"/>' },
    { n: 'Photos duotone', d: '<path d="M4.5 2.5h8.5a1.5 1.5 0 0 1 1.5 1.5v7"/><rect x="1.5" y="4.5" width="10" height="9" rx="1.5"' + O + '/><path d="M1.8 12.3L5 9.3l2.5 2.2 1.5-1.2 2.3 2"/>' },
    { n: 'Boîtier duotone', d: '<path d="' + camBody + '"' + O + '/><circle cx="8" cy="8.8" r="2.5"/>' },
    { n: 'Visée duotone', d: '<path d="' + corners + '"/><circle cx="8" cy="8" r="2.5"' + O + '/>' },
    { n: 'Écran sélection net', ...M, d: '<path d="M1.5 2.5h13v9h-13zM5.5 14.5h5M8 11.5v3M4.5 7V5h2M11.5 7v2h-2"/>' },
    { n: 'Polaroïd net', ...M, d: '<path d="M2.5 1.5h11v13h-11zM4.5 3.5h7v7h-7z"/>' },
    { n: 'Diaphragme net', ...M, d: camE },
    { n: 'Photos nettes', ...M, d: '<path d="M4.5 2.5h10v9"/><path d="M1.5 4.5h10v9h-10z"/><path d="M1.5 12l3.5-3 2.5 2 1.5-1 2.5 2"/>' },
  ])

  // ───────────────────────── folder ─────────────────────────
  // A dossier classique · B dossier ouvert · C onglet + rabat · D dossier de clips · E dossier + flèche · F pochette géométrique
  const fold = 'M1.5 4a1 1 0 0 1 1-1h3.6l1.5 1.5h5.9a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1z'
  const foldSharp = 'M1.5 3h4.5l1.5 1.5h7V13h-13z'
  const foldB = '<path d="M2 12.5V4a1 1 0 0 1 1-1h3l1.5 1.5H12a1 1 0 0 1 1 1V7"/><path d="M2 12.5L4 7h10.5l-2 5.5z"/>'
  const foldC = '<path d="M1.5 4.5A1.5 1.5 0 0 1 3 3h3l1.5 1.5H13A1.5 1.5 0 0 1 14.5 6v6a1.5 1.5 0 0 1-1.5 1.5H3A1.5 1.5 0 0 1 1.5 12z"/><path d="M1.5 6.5h13"/>'
  const play = 'M7 7.3v3.4l2.8-1.7z'
  const arrow = 'M8 11.2V7.3M6.4 8.9L8 7.3l1.6 1.6'
  const foldF = '<path d="M1.5 5.5h13v8h-13zM1.5 5.5v-3h5l1.5 3"/>'
  ICONS.add('folder', [
    { n: 'Dossier classique', d: '<path d="' + fold + '"/>' },
    { n: 'Dossier ouvert', d: foldB },
    { n: 'Onglet + rabat', d: foldC },
    { n: 'Dossier de clips', d: '<path d="' + fold + '"/><path d="' + play + '"/>' },
    { n: 'Dossier + flèche fin', w: T, d: '<path d="' + fold + '"/><path d="' + arrow + '"/>' },
    { n: 'Pochette fine', w: T, d: foldF },
    { n: 'Dossier fin', w: T, d: '<path d="' + fold + '"/>' },
    { n: 'Ouvert fin', w: T, d: foldB },
    { n: 'Onglet + rabat gras', w: B, d: foldC },
    { n: 'Clips gras', w: B, d: '<path d="' + fold + '"/><path d="M7 7.6v2.8l2.3-1.4z"' + S + '/>' },
    { n: 'Flèche grasse', w: B, d: '<path d="' + fold + '"/><path d="M8 11V7.8M6.5 9.3L8 7.8l1.5 1.5"/>' },
    { n: 'Pochette grasse', w: B, d: foldF },
    { n: 'Dossier plein', d: '<path d="M1 3.8A1.3 1.3 0 0 1 2.3 2.5h3.9l1.5 1.5h6A1.3 1.3 0 0 1 15 5.3v7A1.3 1.3 0 0 1 13.7 13.6H2.3A1.3 1.3 0 0 1 1 12.3z"' + S + '/>' },
    { n: 'Ouvert plein', d: '<path d="M1 12V3.5a1 1 0 0 1 1-1h3.8L7.3 4H12a1 1 0 0 1 1 1v1H3.6z"' + S + '/><path d="M2.3 13.5l2-6h11l-2 6z"' + S + '/>' },
    { n: 'Onglet + corps pleins', d: '<path d="M1 4a1.5 1.5 0 0 1 1.5-1.5h3.2L7.2 4h6.3A1.5 1.5 0 0 1 15 5.5V6H1z"' + S + '/><path d="M1 7h14v5.5a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 1 12.5z"' + S + '/>' },
    { n: 'Clips plein', d: '<path fill-rule="evenodd" d="M1 3.8A1.3 1.3 0 0 1 2.3 2.5h3.9l1.5 1.5h6A1.3 1.3 0 0 1 15 5.3v7A1.3 1.3 0 0 1 13.7 13.6H2.3A1.3 1.3 0 0 1 1 12.3zM6.8 6.8v4l3.3-2z"' + S + '/>' },
    { n: 'Flèche duotone', d: '<path d="' + fold + '"' + O + '/><path d="' + arrow + '"/>' },
    { n: 'Pochette duotone', d: '<path d="M1.5 5.5v-3h5l1.5 3z"' + ON + '/><path d="M1.5 5.5h13v8h-13z"' + O + '/><path d="M1.5 5.5v-3h5l1.5 3"/>' },
    { n: 'Dossier duotone', d: '<path d="' + fold + '"' + O + '/>' },
    { n: 'Ouvert duotone', d: '<path d="M2 12.5V4a1 1 0 0 1 1-1h3l1.5 1.5H12a1 1 0 0 1 1 1V7"/><path d="M2 12.5L4 7h10.5l-2 5.5z"' + O + '/>' },
    { n: 'Onglet net', ...M, d: '<path d="' + foldSharp + 'M1.5 6.5h13"/>' },
    { n: 'Clips net', ...M, d: '<path d="' + foldSharp + '"/><path d="' + play + '"/>' },
    { n: 'Flèche nette', ...M, d: '<path d="' + foldSharp + '"/><path d="' + arrow + '"/>' },
    { n: 'Pochette nette', ...M, d: foldF },
  ])

  // ───────────────────────── tiles (vue grille / image du jeu) ─────────────────────────
  // A 2×2 · B fenêtre en croix · C mosaïque · D 3×3 · E cadre image · F 4 ronds
  const tilesA = '<rect x="1.5" y="1.5" width="5.5" height="5.5" rx="1"/><rect x="9" y="1.5" width="5.5" height="5.5" rx="1"/><rect x="1.5" y="9" width="5.5" height="5.5" rx="1"/><rect x="9" y="9" width="5.5" height="5.5" rx="1"/>'
  const tilesB = '<rect x="1.5" y="1.5" width="13" height="13" rx="1.5"/><path d="M8 1.5v13M1.5 8h13"/>'
  const tilesC = '<rect x="1.5" y="1.5" width="5.5" height="13" rx="1"/><rect x="9" y="1.5" width="5.5" height="5.5" rx="1"/><rect x="9" y="9" width="5.5" height="5.5" rx="1"/>'
  const tilesE = '<rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><circle cx="5.5" cy="6.2" r="1.3"/><path d="M14.5 11l-4-3.5-6.5 6"/>'
  const tilesF = '<circle cx="4.5" cy="4.5" r="2.8"/><circle cx="11.5" cy="4.5" r="2.8"/><circle cx="4.5" cy="11.5" r="2.8"/><circle cx="11.5" cy="11.5" r="2.8"/>'
  ICONS.add('tiles', [
    { n: 'Grille 2×2', d: tilesA },
    { n: 'Fenêtre en croix', d: tilesB },
    { n: 'Mosaïque', d: tilesC },
    { n: 'Grille 3×3', d: grid3(3, '.6') },
    { n: 'Cadre image fin', w: T, d: tilesE },
    { n: 'Quatre ronds fins', w: T, d: tilesF },
    { n: 'Grille 2×2 fine', w: T, d: tilesA },
    { n: 'Croix fine', w: T, d: tilesB },
    { n: 'Mosaïque grasse', w: B, d: tilesC },
    { n: 'Grille 3×3 grasse', w: B, d: grid3(3, '.5') },
    { n: 'Cadre image gras', w: B, d: '<rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><circle cx="5.5" cy="6.3" r="1"' + S + '/><path d="M14.5 11.2l-3.8-3.4-6.2 5.7"/>' },
    { n: 'Quatre ronds gras', w: B, d: '<circle cx="4.5" cy="4.5" r="2.6"/><circle cx="11.5" cy="4.5" r="2.6"/><circle cx="4.5" cy="11.5" r="2.6"/><circle cx="11.5" cy="11.5" r="2.6"/>' },
    { n: 'Pavés pleins', d: '<rect x="1" y="1" width="6.25" height="6.25" rx="1.2"' + S + '/><rect x="8.75" y="1" width="6.25" height="6.25" rx="1.2"' + S + '/><rect x="1" y="8.75" width="6.25" height="6.25" rx="1.2"' + S + '/><rect x="8.75" y="8.75" width="6.25" height="6.25" rx="1.2"' + S + '/>' },
    { n: 'Fenêtre 4 vitres', d: '<path d="M1 2.5A1.5 1.5 0 0 1 2.5 1h4.75v6.25H1zM8.75 1h4.75A1.5 1.5 0 0 1 15 2.5v4.75H8.75zM1 8.75h6.25V15H2.5A1.5 1.5 0 0 1 1 13.5zM8.75 8.75H15v4.75A1.5 1.5 0 0 1 13.5 15H8.75z"' + S + '/>' },
    { n: 'Mosaïque pleine', d: '<rect x="1" y="1" width="6.25" height="14" rx="1.2"' + S + '/><rect x="8.75" y="1" width="6.25" height="6.25" rx="1.2"' + S + '/><rect x="8.75" y="8.75" width="6.25" height="6.25" rx="1.2"' + S + '/>' },
    { n: '3×3 pleine', d: '<g transform="translate(-.5 -.5)">' + grid3(4, '.8', S) + '</g>' },
    { n: 'Cadre image duotone', d: '<rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><path d="M14.5 11l-4-3.5-6.5 6h9a1.5 1.5 0 0 0 1.5-1.5z"' + ON + '/><path d="M14.5 11l-4-3.5-6.5 6"/><circle cx="5.5" cy="6.2" r="1.3"/>' },
    { n: 'Ronds duotone', d: '<circle cx="4.5" cy="4.5" r="2.8"' + O + '/><circle cx="11.5" cy="4.5" r="2.8"/><circle cx="4.5" cy="11.5" r="2.8"/><circle cx="11.5" cy="11.5" r="2.8"' + O + '/>' },
    { n: '2×2 duotone', d: '<rect x="1.5" y="1.5" width="5.5" height="5.5" rx="1"' + O + '/><rect x="9" y="1.5" width="5.5" height="5.5" rx="1"/><rect x="1.5" y="9" width="5.5" height="5.5" rx="1"/><rect x="9" y="9" width="5.5" height="5.5" rx="1"' + O + '/>' },
    { n: 'Croix duotone', d: '<rect x="1.5" y="1.5" width="13" height="13" rx="1.5"' + O + '/><path d="M8 1.5v13M1.5 8h13"/>' },
    { n: 'Mosaïque nette', ...M, d: '<path d="M1.5 1.5H7v13H1.5zM9 1.5h5.5V7H9zM9 9h5.5v5.5H9z"/>' },
    { n: '3×3 nette', ...M, d: grid3(3, '0') },
    { n: 'Cadre image net', ...M, d: '<path d="M1.5 2.5h13v11h-13z"/><path d="M14.5 11l-4-3.5-6.5 6"/><path d="M4.5 5h2v2h-2z"/>' },
    { n: 'Quatre losanges', ...M, d: '<path d="M4.5 1.5l3 3-3 3-3-3zM11.5 1.5l3 3-3 3-3-3zM4.5 8.5l3 3-3 3-3-3zM11.5 8.5l3 3-3 3-3-3z"/>' },
  ])

  // ───────────────────────── list (vue liste) ─────────────────────────
  // A puces carrées · B liste cadrée · C vignettes + 2 lignes · D lignes serrées · E puces rondes · F pilules
  const listA = '<rect x="1.5" y="2.5" width="2" height="2" rx=".5"/><rect x="1.5" y="7" width="2" height="2" rx=".5"/><rect x="1.5" y="11.5" width="2" height="2" rx=".5"/><path d="M6 3.5h8.5M6 8h8.5M6 12.5h8.5"/>'
  const listB = '<rect x="1.5" y="1.5" width="13" height="13" rx="1.5"/><path d="M4.5 5h0M6.5 5h5M4.5 8h0M6.5 8h5M4.5 11h0M6.5 11h5"/>'
  const listC = '<rect x="1.5" y="2" width="4.5" height="4.5" rx="1"/><rect x="1.5" y="9.5" width="4.5" height="4.5" rx="1"/><path d="M8.5 3h6M8.5 5.5h4M8.5 10.5h6M8.5 13h4"/>'
  const listD = '<path d="M1.5 2.5h1M5 2.5h9.5M1.5 6.2h1M5 6.2h9.5M1.5 9.8h1M5 9.8h9.5M1.5 13.5h1M5 13.5h9.5"/>'
  const listE = '<circle cx="2.8" cy="3.5" r="1.3"/><circle cx="2.8" cy="8" r="1.3"/><circle cx="2.8" cy="12.5" r="1.3"/><path d="M6.5 3.5h8M6.5 8h8M6.5 12.5h8"/>'
  const listF = '<rect x="1.5" y="1.5" width="13" height="3" rx="1.5"/><rect x="1.5" y="6.5" width="13" height="3" rx="1.5"/><rect x="1.5" y="11.5" width="13" height="3" rx="1.5"/>'
  ICONS.add('list', [
    { n: 'Puces carrées', d: listA },
    { n: 'Liste cadrée', d: listB },
    { n: 'Vignettes + texte', d: listC },
    { n: 'Lignes serrées', d: listD },
    { n: 'Puces rondes fines', w: T, d: listE },
    { n: 'Pilules fines', w: T, d: listF },
    { n: 'Puces carrées fines', w: T, d: listA },
    { n: 'Cadrée fine', w: T, d: listB },
    { n: 'Vignettes grasses', w: B, d: '<rect x="1.5" y="2" width="4.5" height="4.5" rx="1"/><rect x="1.5" y="9.5" width="4.5" height="4.5" rx="1"/><path d="M8.5 3.2h6M8.5 5.5h3.5M8.5 10.7h6M8.5 13h3.5" stroke-width="1.4"/>' },
    { n: 'Serrées grasses', w: B, d: '<path d="M1.5 2.5h.5M5 2.5h9.5M1.5 6.2h.5M5 6.2h9.5M1.5 9.8h.5M5 9.8h9.5M1.5 13.5h.5M5 13.5h9.5"/>' },
    { n: 'Puces rondes grasses', w: B, d: '<circle cx="2.8" cy="3.5" r="1.4"' + S + '/><circle cx="2.8" cy="8" r="1.4"' + S + '/><circle cx="2.8" cy="12.5" r="1.4"' + S + '/><path d="M6.5 3.5h8M6.5 8h8M6.5 12.5h8"/>' },
    { n: 'Pilules grasses', w: B, d: '<rect x="1.5" y="1.5" width="13" height="3" rx="1.5"/><rect x="1.5" y="6.5" width="13" height="3" rx="1.5"/><rect x="1.5" y="11.5" width="13" height="3" rx="1.5"/>' },
    { n: 'Puces + barres pleines', d: '<rect x="1" y="2" width="3" height="3" rx=".7"' + S + '/><rect x="1" y="6.5" width="3" height="3" rx=".7"' + S + '/><rect x="1" y="11" width="3" height="3" rx=".7"' + S + '/><rect x="5.5" y="2.6" width="9.5" height="1.8" rx=".9"' + S + '/><rect x="5.5" y="7.1" width="9.5" height="1.8" rx=".9"' + S + '/><rect x="5.5" y="11.6" width="9.5" height="1.8" rx=".9"' + S + '/>' },
    { n: 'Cadrée pleine', d: '<path fill-rule="evenodd" d="M2.5 1h11A1.5 1.5 0 0 1 15 2.5v11a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 1 13.5v-11A1.5 1.5 0 0 1 2.5 1zM4 4.2h1.6v1.6H4zM6.8 4.2H12v1.6H6.8zM4 7.2h1.6v1.6H4zM6.8 7.2H12v1.6H6.8zM4 10.2h1.6v1.6H4zM6.8 10.2H12v1.6H6.8z"' + S + '/>' },
    { n: 'Vignettes pleines', d: '<rect x="1" y="1.5" width="5.5" height="5.5" rx="1.2"' + S + '/><rect x="1" y="9" width="5.5" height="5.5" rx="1.2"' + S + '/><path d="M8.5 3h6M8.5 5.5h4M8.5 10.5h6M8.5 13h4"/>' },
    { n: 'Serrées pleines', d: '<rect x="1" y="1.5" width="2" height="2" rx=".5"' + S + '/><rect x="1" y="5.2" width="2" height="2" rx=".5"' + S + '/><rect x="1" y="8.8" width="2" height="2" rx=".5"' + S + '/><rect x="1" y="12.5" width="2" height="2" rx=".5"' + S + '/><rect x="4.5" y="1.6" width="10.5" height="1.8" rx=".9"' + S + '/><rect x="4.5" y="5.3" width="10.5" height="1.8" rx=".9"' + S + '/><rect x="4.5" y="8.9" width="10.5" height="1.8" rx=".9"' + S + '/><rect x="4.5" y="12.6" width="10.5" height="1.8" rx=".9"' + S + '/>' },
    { n: 'Puces rondes duotone', d: '<circle cx="2.8" cy="3.5" r="1.3"' + O + '/><circle cx="2.8" cy="8" r="1.3"' + O + '/><circle cx="2.8" cy="12.5" r="1.3"' + O + '/><path d="M6.5 3.5h8M6.5 8h8M6.5 12.5h8"/>' },
    { n: 'Pilule choisie', d: '<rect x="1.5" y="1.5" width="13" height="3" rx="1.5"' + O + '/><rect x="1.5" y="6.5" width="13" height="3" rx="1.5"/><rect x="1.5" y="11.5" width="13" height="3" rx="1.5"/>' },
    { n: 'Puces duotone', d: '<rect x="1.5" y="2.5" width="2" height="2" rx=".5"' + O + '/><rect x="1.5" y="7" width="2" height="2" rx=".5"' + O + '/><rect x="1.5" y="11.5" width="2" height="2" rx=".5"' + O + '/><path d="M6 3.5h8.5M6 8h8.5M6 12.5h8.5"/>' },
    { n: 'Cadrée duotone', d: '<rect x="1.5" y="1.5" width="13" height="13" rx="1.5"' + O + '/><path d="M4.5 5h0M6.5 5h5M4.5 8h0M6.5 8h5M4.5 11h0M6.5 11h5"/>' },
    { n: 'Vignettes nettes', ...M, d: '<path d="M1.5 2h4.5v4.5H1.5zM1.5 9.5h4.5V14H1.5zM8.5 3h6M8.5 5.5h4M8.5 10.5h6M8.5 13h4"/>' },
    { n: 'Serrées nettes', ...M, d: listD },
    { n: 'Puces losanges', ...M, d: '<path d="M2.8 2l1.5 1.5-1.5 1.5-1.5-1.5zM2.8 6.5L4.3 8 2.8 9.5 1.3 8zM2.8 11l1.5 1.5L2.8 14l-1.5-1.5zM6.5 3.5h8M6.5 8h8M6.5 12.5h8"/>' },
    { n: 'Rangées nettes', ...M, d: '<path d="M1.5 1.5h13v3h-13zM1.5 6.5h13v3h-13zM1.5 11.5h13v3h-13z"/>' },
  ])

  // ───────────────────────── details (vue détails / tableau) ─────────────────────────
  // A lignes + colonne · B tableau cadré · C en-tête + cellules · D grille serrée · E icône + colonnes · F pilules à colonnes
  const detA = '<path d="M1.5 3.5h13M1.5 8h13M1.5 12.5h13M5.5 2v12"/>'
  const detB = '<rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><path d="M1.5 6.2h13M1.5 9.8h13M5.5 2.5v11"/>'
  const detC = '<rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><path d="M1.5 5.5h13M4 8.3h2M8 8.3h4.5M4 11h2M8 11h4.5"/>'
  const detD = '<path d="M1.5 3h13M1.5 6.3h13M1.5 9.7h13M1.5 13h13M5.5 3v10M10.5 3v10"/>'
  const detE = '<rect x="1.5" y="2.5" width="2" height="2" rx=".5"/><rect x="1.5" y="7" width="2" height="2" rx=".5"/><rect x="1.5" y="11.5" width="2" height="2" rx=".5"/><path d="M5.5 3.5h5M12.5 3.5h2M5.5 8h5M12.5 8h2M5.5 12.5h5M12.5 12.5h2"/>'
  const detF = '<rect x="1.5" y="1.5" width="13" height="3" rx="1.5"/><rect x="1.5" y="6.5" width="13" height="3" rx="1.5"/><rect x="1.5" y="11.5" width="13" height="3" rx="1.5"/><path d="M6 1.5v3M6 6.5v3M6 11.5v3"/>'
  ICONS.add('details', [
    { n: 'Lignes + colonne', d: detA },
    { n: 'Tableau cadré', d: detB },
    { n: 'En-tête + cellules', d: detC },
    { n: 'Grille serrée', d: detD },
    { n: 'Icône + colonnes fine', w: T, d: detE },
    { n: 'Pilules à colonnes fines', w: T, d: detF },
    { n: 'Lignes + colonne fine', w: T, d: detA },
    { n: 'Tableau fin', w: T, d: detB },
    { n: 'En-tête gras', w: B, d: '<rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><path d="M1.5 6h13M4 9.5h1.5M8 9.5h4"/>' },
    { n: 'Grille grasse', w: B, d: '<path d="M1.5 3h13M1.5 8h13M1.5 13h13M5.5 3v10M10.5 3v10"/>' },
    { n: 'Icône + colonnes grasses', w: B, d: '<rect x="1.5" y="2.6" width="1.8" height="1.8" rx=".4"' + S + '/><rect x="1.5" y="7.1" width="1.8" height="1.8" rx=".4"' + S + '/><rect x="1.5" y="11.6" width="1.8" height="1.8" rx=".4"' + S + '/><path d="M5.5 3.5h5M13 3.5h1.5M5.5 8h5M13 8h1.5M5.5 12.5h5M13 12.5h1.5"/>' },
    { n: 'Pilules à colonnes grasses', w: B, d: detF },
    { n: 'Barres à colonnes', d: '<rect x="1" y="2.5" width="3.5" height="2" rx=".6"' + S + '/><rect x="6" y="2.5" width="9" height="2" rx=".6"' + S + '/><rect x="1" y="7" width="3.5" height="2" rx=".6"' + S + '/><rect x="6" y="7" width="9" height="2" rx=".6"' + S + '/><rect x="1" y="11.5" width="3.5" height="2" rx=".6"' + S + '/><rect x="6" y="11.5" width="9" height="2" rx=".6"' + S + '/>' },
    { n: 'Tableau plein', d: '<path fill-rule="evenodd" d="M2.5 2h11A1.5 1.5 0 0 1 15 3.5v9a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 1 12.5v-9A1.5 1.5 0 0 1 2.5 2zM2.5 3.5H5v2H2.5zM6.5 3.5h7v2h-7zM2.5 7H5v2H2.5zM6.5 7h7v2h-7zM2.5 10.5H5v2H2.5zM6.5 10.5h7v2h-7z"' + S + '/>' },
    { n: 'En-tête plein', d: '<path d="M1 4a1.5 1.5 0 0 1 1.5-1.5h11A1.5 1.5 0 0 1 15 4v1.8H1z"' + S + '/><path d="M1.7 5.5v6.8a1 1 0 0 0 1 1h10.6a1 1 0 0 0 1-1V5.5"/><path d="M4 8.5h2M8 8.5h4M4 11h2M8 11h4"/>' },
    { n: 'Cellules pleines', d: '<g' + S + '><rect x="1" y="1.5" width="4" height="2.5" rx=".5"/><rect x="6" y="1.5" width="4" height="2.5" rx=".5"/><rect x="11" y="1.5" width="4" height="2.5" rx=".5"/><rect x="1" y="5" width="4" height="2.5" rx=".5"/><rect x="6" y="5" width="4" height="2.5" rx=".5"/><rect x="11" y="5" width="4" height="2.5" rx=".5"/><rect x="1" y="8.5" width="4" height="2.5" rx=".5"/><rect x="6" y="8.5" width="4" height="2.5" rx=".5"/><rect x="11" y="8.5" width="4" height="2.5" rx=".5"/><rect x="1" y="12" width="4" height="2.5" rx=".5"/><rect x="6" y="12" width="4" height="2.5" rx=".5"/><rect x="11" y="12" width="4" height="2.5" rx=".5"/></g>' },
    { n: 'Icône + colonnes duotone', d: '<rect x="1.5" y="2.5" width="2" height="2" rx=".5"' + O + '/><rect x="1.5" y="7" width="2" height="2" rx=".5"' + O + '/><rect x="1.5" y="11.5" width="2" height="2" rx=".5"' + O + '/><path d="M5.5 3.5h5M12.5 3.5h2M5.5 8h5M12.5 8h2M5.5 12.5h5M12.5 12.5h2"/>' },
    { n: 'Ligne choisie', d: '<rect x="1.5" y="1.5" width="13" height="3" rx="1.5"' + O + '/><rect x="1.5" y="6.5" width="13" height="3" rx="1.5"/><rect x="1.5" y="11.5" width="13" height="3" rx="1.5"/><path d="M6 1.5v3M6 6.5v3M6 11.5v3"/>' },
    { n: 'Lignes zébrées', d: '<rect x="1.5" y="5.75" width="13" height="4.5"' + ON + '/><path d="M1.5 3.5h13M1.5 8h13M1.5 12.5h13M5.5 2v12"/>' },
    { n: 'En-tête duotone', d: '<path d="M1.5 4A1.5 1.5 0 0 1 3 2.5h10A1.5 1.5 0 0 1 14.5 4v2.2h-13z"' + ON + '/>' + detB },
    { n: 'En-tête net', ...M, d: '<path d="M1.5 2.5h13v11h-13zM1.5 5.5h13M4 8.3h2M8 8.3h4.5M4 11h2M8 11h4.5"/>' },
    { n: 'Grille nette', ...M, d: '<path d="M1.5 2.5h13v11h-13zM1.5 6.2h13M1.5 9.8h13M5.5 2.5v11M10.5 2.5v11"/>' },
    { n: 'Icône + colonnes nettes', ...M, d: '<path d="M1.5 2.5h2v2h-2zM1.5 7h2v2h-2zM1.5 11.5h2v2h-2zM5.5 3.5h5M12.5 3.5h2M5.5 8h5M12.5 8h2M5.5 12.5h5M12.5 12.5h2"/>' },
    { n: 'Rangées à colonnes nettes', ...M, d: '<path d="M1.5 1.5h13v3h-13zM1.5 6.5h13v3h-13zM1.5 11.5h13v3h-13zM6 1.5v3M6 6.5v3M6 11.5v3"/>' },
  ])

  // ───────────────────────── search ─────────────────────────
  // A loupe · B loupe + reflet · C manche épais · D barre de recherche · E lignes + loupe · F loupe Windows (manche à gauche)
  const srA = '<circle cx="6.8" cy="6.8" r="4.8"/><path d="M10.3 10.3l4.2 4.2"/>'
  const glint = '<path d="M4.4 6.4a2.5 2.5 0 0 1 2-2"/>'
  const srC = '<circle cx="6.5" cy="6.5" r="4.5"/><path d="M10.8 10.8l3 3" stroke-width="2.6"/>'
  const srD = '<rect x="1.5" y="4" width="13" height="8" rx="4"/><circle cx="5.6" cy="7.6" r="1.8"/><path d="M6.9 8.9l1.3 1.3"/>'
  const srE = '<path d="M1.5 3.5h9M1.5 7h4M1.5 10.5h3"/><circle cx="10" cy="9.5" r="3"/><path d="M12.2 11.7l2.3 2.3"/>'
  const srF = '<circle cx="9.2" cy="6.8" r="4.8"/><path d="M5.7 10.3l-4.2 4.2"/>'
  ICONS.add('search', [
    { n: 'Loupe', d: srA },
    { n: 'Loupe + reflet', d: srA + glint },
    { n: 'Manche épais', d: srC },
    { n: 'Barre de recherche', d: srD },
    { n: 'Lignes + loupe fines', w: T, d: srE },
    { n: 'Loupe Windows fine', w: T, d: srF },
    { n: 'Loupe fine', w: T, d: srA },
    { n: 'Reflet fin', w: T, d: srA + glint },
    { n: 'Manche épais gras', w: B, d: '<circle cx="6.5" cy="6.5" r="4.5"/><path d="M10.6 10.6l3.2 3.2" stroke-width="2.8"/>' },
    { n: 'Barre grasse', w: B, d: '<rect x="1.5" y="3.5" width="13" height="9" rx="4.5"/><circle cx="6" cy="7.6" r="1.8"/><path d="M7.4 9l1.2 1.2"/>' },
    { n: 'Lignes + loupe grasses', w: B, d: '<path d="M1.5 3h9M1.5 7h4M1.5 11h3"/><circle cx="10" cy="9.5" r="3"/><path d="M12.3 11.8l2.2 2.2"/>' },
    { n: 'Loupe Windows grasse', w: B, d: srF },
    { n: 'Anneau plein', d: '<path fill-rule="evenodd" d="M1.6 6.8a5.2 5.2 0 1 0 10.4 0a5.2 5.2 0 1 0-10.4 0zM3.6 6.8a3.2 3.2 0 1 0 6.4 0a3.2 3.2 0 1 0-6.4 0z"' + S + '/><path d="M10.6 10.6l3.6 3.6" stroke-width="2.2"/>' },
    { n: 'Lentille pleine', d: '<path fill-rule="evenodd" d="M1.8 6.8a5 5 0 1 0 10 0a5 5 0 1 0-10 0zM4 5.6a1.4 1.4 0 1 0 2.8 0a1.4 1.4 0 1 0-2.8 0z"' + S + '/><path d="M10.5 10.5l3.8 3.8" stroke-width="2"/>' },
    { n: 'Manche plein', d: '<path fill-rule="evenodd" d="M1.5 6.5a5 5 0 1 0 10 0a5 5 0 1 0-10 0zM3.4 6.5a3.1 3.1 0 1 0 6.2 0a3.1 3.1 0 1 0-6.2 0z"' + S + '/><rect x="9.9" y="11.2" width="5.6" height="2.8" rx="1.4" transform="rotate(45 12.7 12.6)"' + S + '/>' },
    { n: 'Barre pleine', d: '<path fill-rule="evenodd" d="M5 4h6a4 4 0 0 1 0 8H5a4 4 0 0 1 0-8zM3 7.6a2.2 2.2 0 1 0 4.4 0a2.2 2.2 0 1 0-4.4 0zM4 7.6a1.2 1.2 0 1 1 2.4 0a1.2 1.2 0 1 1-2.4 0zM6.5 9.6l.7-.7 1.6 1.6-.7.7z"' + S + '/>' },
    { n: 'Lignes + loupe duotone', d: '<path d="M1.5 3.5h9M1.5 7h4M1.5 10.5h3"/><circle cx="10" cy="9.5" r="3"' + O + '/><path d="M12.2 11.7l2.3 2.3"/>' },
    { n: 'Loupe Windows duotone', d: '<circle cx="9.2" cy="6.8" r="4.8"' + O + '/><path d="M5.7 10.3l-4.2 4.2"/>' },
    { n: 'Loupe duotone', d: '<circle cx="6.8" cy="6.8" r="4.8"' + O + '/><path d="M10.3 10.3l4.2 4.2"/>' },
    { n: 'Reflet duotone', d: '<circle cx="6.8" cy="6.8" r="4.8"' + O + '/><path d="M10.3 10.3l4.2 4.2"/>' + glint },
    { n: 'Manche épais net', ...M, d: '<circle cx="6.5" cy="6.5" r="4.5"/><path d="M9.8 9.8l4.7 4.7" stroke-width="2.4"/>' },
    { n: 'Champ net', ...M, d: '<path d="M1.5 4h13v8h-13z"/><circle cx="5.6" cy="7.6" r="1.8"/><path d="M6.9 8.9l1.6 1.6"/>' },
    { n: 'Lignes + loupe nettes', ...M, d: '<path d="M1.5 3.5h9M1.5 7h4M1.5 10.5h3"/><circle cx="10" cy="9.5" r="3"/><path d="M12.1 11.6l2.4 2.4"/>' },
    { n: 'Loupe Windows nette', ...M, d: '<circle cx="9.2" cy="6.8" r="4.8"/><path d="M5.8 10.2L1.5 14.5"/>' },
  ])
})()
