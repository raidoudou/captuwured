/*
 * Actions: rename, trash, copy, link, share, cloud, retry. 24 proposals each.
 *
 * Style index (same slot = same treatment across the 7 icons, so a whole family can be picked):
 *   01-04  Contour 1.4, coins ronds        (metaphors M1, M2, M3, M4)
 *   05-08  Fin 1.1, coins ronds            (M5, M6, M1, M2)
 *   09-12  Gras 1.8, coins ronds           (M3, M4, M5, M6)
 *   13-16  Plein (formes remplies)         (M1, M2, M3, M4)
 *   17-20  Bicolore (contour 1.4 + aplat .3) (M5, M6, M1, M2)
 *   21-24  Anguleux 1.5, onglet / bouts carrés (M3, M4, M5, M6)
 * Each metaphor appears in 4 treatments.
 *
 * Metaphors:
 *   rename: M1 crayon, M2 champ + curseur, M3 "A" + curseur, M4 crayon sur ligne, M5 champ + crayon, M6 lignes + curseur
 *   trash:  M1 corbeille, M2 poubelle couvercle, M3 couvercle soulevé, M4 rond barré, M5 gomme, M6 seau
 *   copy:   M1 deux feuilles, M2 feuille fantôme, M3 feuille cornée, M4 pile triple, M5 dupliquer +, M6 presse-papiers
 *   link:   M1 maillons diagonaux, M2 maillons horizontaux, M3 anneaux, M4 lien externe, M5 nœuds reliés, M6 lien souligné
 *   share:  M1 flèche hors du plateau, M2 trois nœuds, M3 avion en papier, M4 flèche de transfert, M5 boîte + flèche, M6 diffusion
 *   cloud:  M1 nuage, M2 nuage + flèche, M3 globe, M4 nuage + coche, M5 serveur, M6 envoi vers le haut
 *   retry:  M1 flèche horaire, M2 deux flèches, M3 flèche anti-horaire, M4 crochet retour, M5 pointe pleine, M6 recommencer
 */
(function () {
  var F = ' fill="currentColor" stroke="none"'
  var FE = ' fill="currentColor" fill-rule="evenodd" stroke="none"'
  var T = ' fill="currentColor" fill-opacity=".3" stroke="none"'
  var M = { w: 1.5, j: 'miter', cap: 'square' }
  function m(n, d, o) { var e = { n: n, d: d }; o = o || {}; for (var k in o) e[k] = o[k]; return e }
  var thin = { w: 1.1 }, bold = { w: 1.8 }, sol = { w: 1.5 }

  /* ---------- rename ---------- */
  var R1 = '<path d="M10.5 2.5l3 3L6 13H3v-3z"/><path d="M9 4l3 3"/>'
  var R2 = '<path d="M8.5 4.5H3A1.5 1.5 0 0 0 1.5 6v4A1.5 1.5 0 0 0 3 11.5h5.5M11.5 4.5H13A1.5 1.5 0 0 1 14.5 6v4a1.5 1.5 0 0 1-1.5 1.5h-1.5"/><path d="M4 8h2.5"/><path d="M10 2.5v11M8.8 2.5h2.4M8.8 13.5h2.4"/>'
  var R3 = '<path d="M1.8 12.5L5 3.5l3.2 9M3 9.5h4"/><path d="M12 3v10M10.5 3h3M10.5 13h3"/>'
  var R4 = '<path d="M10.5 2l2.5 2.5L7 10.5H4.5V8z"/><path d="M9.2 3.3l2.5 2.5"/><path d="M2 13.5h12"/>'
  var R5 = '<path d="M7.5 11.5H3A1.5 1.5 0 0 1 1.5 10V6A1.5 1.5 0 0 1 3 4.5h10A1.5 1.5 0 0 1 14.5 6v1"/><path d="M4 8h3"/><path d="M12.8 8.2l1.7 1.7-4.1 4.1H8.7v-1.7z"/>'
  var R6 = '<path d="M2 4.5h6M2 8h7M2 11.5h4.5"/><path d="M12 2.5v11M10.5 2.5h3M10.5 13.5h3"/>'
  ICONS.add('rename', [
    m('Crayon', R1),
    m('Champ et curseur', R2),
    m('A et curseur', R3),
    m('Crayon sur ligne', R4),
    m('Champ et crayon fin', R5, thin),
    m('Lignes et curseur fin', R6, thin),
    m('Crayon fin', R1, thin),
    m('Champ et curseur fin', R2, thin),
    m('A et curseur gras', R3, bold),
    m('Crayon sur ligne gras', R4, bold),
    m('Champ et crayon gras', R5, bold),
    m('Lignes et curseur gras', R6, bold),
    m('Crayon plein', '<path d="M10.5 2.5l3 3-.7.7-3-3z"' + F + '/><path d="M9.2 3.8l3 3L6 13H3v-3z"' + F + '/>', sol),
    m('Champ plein', '<path d="M3 4.5h5v7H3a1.5 1.5 0 0 1-1.5-1.5V6A1.5 1.5 0 0 1 3 4.5z"' + F + '/><path d="M12 4.5h1A1.5 1.5 0 0 1 14.5 6v4a1.5 1.5 0 0 1-1.5 1.5h-1z"' + F + '/><path d="M10 2.5v11M8.8 2.5h2.4M8.8 13.5h2.4"/>', sol),
    m('A plein et curseur', '<path d="M5 3h1.6l3.4 10H8.2l-.8-2.5H4.2L3.4 13H1.6zM4.7 9h2.2L5.8 5.6z"' + FE + '/><path d="M12.5 3v10M11 3h3M11 13h3"/>', sol),
    m('Crayon plein sur ligne', '<path d="M10.5 2l2.5 2.5-.6.6-2.5-2.5z"' + F + '/><path d="M9.3 3.2l2.5 2.5-4.8 4.8H4.5V8z"' + F + '/><path d="M2 13.5h12"/>', sol),
    m('Champ et crayon teinté', '<path d="M12.8 8.2l1.7 1.7-4.1 4.1H8.7v-1.7z"' + T + '/>' + R5),
    m('Sélection surlignée', '<rect x="1.5" y="6.3" width="8.5" height="3.4" rx=".6"' + T + '/>' + R6),
    m('Crayon teinté', '<path d="M10.5 2.5l3 3L6 13H3v-3z"' + T + '/>' + R1),
    m('Champ teinté', '<rect x="1.5" y="4.5" width="13" height="7" rx="1.5"' + T + '/>' + R2),
    m('A anguleux', '<path d="M1.8 12.5L5 3.5l3.2 9M3.2 9.5h3.6"/><path d="M12 3v10M10.5 3h3M10.5 13h3"/>', M),
    m('Crayon anguleux', '<path d="M10.5 2l2.5 2.5L7 10.5H4.5V8z"/><path d="M2.5 13.5h11"/>', M),
    m('Champ carré et crayon', '<path d="M7.5 11.5h-6v-7h13V7"/><path d="M4 8h2.5"/><path d="M12.8 8.2l1.7 1.7-4.1 4.1H8.7v-1.7z"/>', M),
    m('Lignes et curseur net', '<path d="M2 4.5h5.5M2 8h6.5M2 11.5h4"/><path d="M12 3v10M10.5 3h3M10.5 13h3"/>', M)
  ])

  /* ---------- trash ---------- */
  var X1 = '<path d="M2.5 4h11M6 4V2.5h4V4M4 4l.7 9.5h6.6L12 4"/><path d="M6.8 6.5v4.5M9.2 6.5v4.5"/>'
  var X2 = '<path d="M2 3.5h12M6 3.5V2h4v1.5"/><rect x="3.5" y="5.5" width="9" height="8" rx="1.5"/><path d="M6.5 8v3M9.5 8v3"/>'
  var X3 = '<path d="M3.5 6.5h9l-.8 7H4.3z"/><path d="M2.5 4.5L13 2.3M6.6 3.6l-.3-1.4 2.9-.6.3 1.4"/><path d="M6.5 8.5v3M9.5 8.5v3"/>'
  var X4 = '<circle cx="8" cy="8" r="6"/><path d="M5.9 5.9l4.2 4.2M10.1 5.9l-4.2 4.2"/>'
  var X5 = '<path d="M9 2.5l4.5 4.5-6.2 6.2-4.5-4.5z"/><path d="M5.9 5.6l4.5 4.5M9.5 13.5H14"/>'
  var X6 = '<ellipse cx="8" cy="3.8" rx="5.5" ry="1.8"/><path d="M2.5 3.8l1.1 8.4a1.5 1.5 0 0 0 1.5 1.3h5.8a1.5 1.5 0 0 0 1.5-1.3l1.1-8.4"/><path d="M6.3 7.3l.2 3.7M9.7 7.3l-.2 3.7"/>'
  ICONS.add('trash', [
    m('Corbeille', X1),
    m('Poubelle à couvercle', X2),
    m('Couvercle soulevé', X3),
    m('Rond barré', X4),
    m('Gomme fine', X5, thin),
    m('Seau fin', X6, thin),
    m('Corbeille fine', X1, thin),
    m('Poubelle fine', X2, thin),
    m('Couvercle soulevé gras', X3, bold),
    m('Rond barré gras', X4, bold),
    m('Gomme grasse', X5, bold),
    m('Seau gras', X6, bold),
    m('Corbeille pleine', '<path d="M2.5 3.5h11M6 3.5V2h4v1.5"/><path d="M3.6 5h8.8l-.7 9H4.3zM6.3 7v4.5h1.1V7zM8.6 7v4.5h1.1V7z"' + FE + '/>', sol),
    m('Poubelle pleine', '<path d="M2 3.5h12M6 3.5V2h4v1.5"/><path d="M5 5.5h6A1.5 1.5 0 0 1 12.5 7v5a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 12V7A1.5 1.5 0 0 1 5 5.5zM6 8v3h1.1V8zM8.9 8v3H10V8z"' + FE + '/>', sol),
    m('Couvercle plein', '<path d="M3.2 6.2h9.6l-.9 8H4.1zM6 8.5v3.5h1.1V8.5zM8.9 8.5v3.5H10V8.5z"' + FE + '/><path d="M2.5 4.5L13 2.3M6.6 3.6l-.3-1.4 2.9-.6.3 1.4"/>', sol),
    m('Pastille croix', '<path d="M2 8a6 6 0 1 0 12 0A6 6 0 1 0 2 8zM6.27 10.79L8 9.06l1.73 1.73 1.06-1.06L9.06 8l1.73-1.73-1.06-1.06L8 6.94 6.27 5.21 5.21 6.27 6.94 8 5.21 9.73z"' + FE + '/>'),
    m('Gomme teintée', '<path d="M2.8 8.7l3.1-3.1 4.5 4.5-3.1 3.1z"' + T + '/>' + X5),
    m('Seau teinté', '<ellipse cx="8" cy="3.8" rx="5.5" ry="1.8"' + T + '/>' + X6),
    m('Corbeille teintée', '<path d="M4 4l.7 9.5h6.6L12 4z"' + T + '/>' + X1),
    m('Poubelle teintée', '<rect x="3.5" y="5.5" width="9" height="8" rx="1.5"' + T + '/>' + X2),
    m('Couvercle anguleux', '<path d="M3.5 6.5h9l-.8 7H4.3z"/><path d="M2.5 4.5L13 2.3M6.6 3.6l-.3-1.4 2.9-.6.3 1.4"/><path d="M6.5 8.5v2.5M9.5 8.5v2.5"/>', M),
    m('Carré barré', '<path d="M2.5 2.5h11v11h-11z"/><path d="M5.8 5.8l4.4 4.4M10.2 5.8l-4.4 4.4"/>', M),
    m('Gomme anguleuse', X5, M),
    m('Seau anguleux', '<ellipse cx="8" cy="3.8" rx="5.5" ry="1.8"/><path d="M2.5 3.8l1.2 9.7h8.6l1.2-9.7"/><path d="M6.3 7.3l.2 3.2M9.7 7.3l-.2 3.2"/>', M)
  ])

  /* ---------- copy ---------- */
  var C1 = '<rect x="5.5" y="5.5" width="8" height="8" rx="1.2"/><path d="M10.5 5.5v-2a1 1 0 0 0-1-1h-6a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2"/>'
  var C2 = '<rect x="5.5" y="5.5" width="8" height="8" rx="1.2"/><path d="M10.5 3.5a1 1 0 0 0-1-1h-6a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1" stroke-dasharray="1.4 1.6"/>'
  var C3 = '<path d="M5.5 5.5H10l3.5 3.5v4.5h-8z"/><path d="M10 5.5V9h3.5"/><path d="M3.5 10.5h-1v-8h7v1"/>'
  var C4 = '<rect x="6.5" y="6.5" width="7" height="7" rx="1"/><path d="M4.5 11.5v-6a1 1 0 0 1 1-1h6M2.5 9.5v-6a1 1 0 0 1 1-1h6"/>'
  var C5 = '<rect x="5.5" y="5.5" width="8" height="8" rx="1.2"/><path d="M9.5 7.5v4M7.5 9.5h4"/><path d="M10.5 3.5a1 1 0 0 0-1-1h-6a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1"/>'
  var C6 = '<path d="M5.5 3h-1A1.5 1.5 0 0 0 3 4.5v8A1.5 1.5 0 0 0 4.5 14h7a1.5 1.5 0 0 0 1.5-1.5v-8A1.5 1.5 0 0 0 11.5 3h-1"/><rect x="5.5" y="1.8" width="5" height="2.6" rx=".8"/><path d="M5.5 8h5M5.5 11h3.5"/>'
  ICONS.add('copy', [
    m('Deux feuilles', C1),
    m('Feuille fantôme', C2),
    m('Feuille cornée', C3),
    m('Pile triple', C4),
    m('Dupliquer fin', C5, thin),
    m('Presse-papiers fin', C6, thin),
    m('Deux feuilles fines', C1, thin),
    m('Fantôme fin', C2, thin),
    m('Feuille cornée grasse', C3, bold),
    m('Pile double grasse', '<rect x="6.5" y="6.5" width="7" height="7" rx="1"/><path d="M3.5 10.5v-6a1 1 0 0 1 1-1h6"/>', bold),
    m('Dupliquer gras', C5, bold),
    m('Presse-papiers gras', C6, bold),
    m('Feuille pleine', '<rect x="5" y="5" width="9" height="9" rx="1.5"' + F + '/><path d="M10.5 3.5a1 1 0 0 0-1-1h-6a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1"/>', sol),
    m('Pleine et fantôme', '<rect x="5" y="5" width="9" height="9" rx="1.5"' + F + '/><path d="M10.5 3.5a1 1 0 0 0-1-1h-6a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1" stroke-dasharray="1.4 1.6"/>', sol),
    m('Cornée pleine', '<path d="M5 5h4.5v4.5H14V14H5z"' + F + '/><path d="M10.6 5l3.4 3.4h-3.4z"' + F + '/><path d="M3.5 10.5h-1v-8h7v1"/>', sol),
    m('Pile pleine', '<rect x="6" y="6" width="8" height="8" rx="1.2"' + F + '/><path d="M4.5 11.5v-6a1 1 0 0 1 1-1h6M2.5 9.5v-6a1 1 0 0 1 1-1h6"/>', sol),
    m('Dupliquer teinté', '<rect x="5.5" y="5.5" width="8" height="8" rx="1.2"' + T + '/>' + C5),
    m('Presse-papiers teinté', '<rect x="3" y="3" width="10" height="11" rx="1.5"' + T + '/>' + C6),
    m('Deux feuilles teintées', '<rect x="5.5" y="5.5" width="8" height="8" rx="1.2"' + T + '/>' + C1),
    m('Fantôme teinté', '<rect x="5.5" y="5.5" width="8" height="8" rx="1.2"' + T + '/>' + C2),
    m('Cornée anguleuse', C3, M),
    m('Pile carrée', '<path d="M6.5 6.5h7v7h-7z"/><path d="M4.5 11.5v-7h7M2.5 9.5v-7h7"/>', { w: 1.2, j: 'miter', cap: 'square' }),
    m('Dupliquer carré', '<path d="M5.5 5.5h8v8h-8z"/><path d="M9.5 7.5v4M7.5 9.5h4"/><path d="M10.5 3V2.5h-8v8H3"/>', M),
    m('Presse-papiers carré', '<path d="M5.5 3H3v10.5h10V3h-2.5"/><path d="M5.5 2h5v2.5h-5z"/><path d="M5.5 8h5M5.5 11h3"/>', M)
  ])

  /* ---------- link ---------- */
  var L1 = '<path d="M6.8 9.2l2.4-2.4"/><path d="M7.5 4.5l1.2-1.2a2.6 2.6 0 0 1 3.7 3.7l-1.2 1.2M8.5 11.5l-1.2 1.2a2.6 2.6 0 0 1-3.7-3.7l1.2-1.2"/>'
  var L2 = '<path d="M6.5 5h-2a3 3 0 0 0 0 6h2M9.5 5h2a3 3 0 0 1 0 6h-2M5.5 8h5"/>'
  var L3 = '<rect x="2.25" y="8" width="7.5" height="4" rx="2" transform="rotate(-45 6 10)"/><rect x="6.25" y="4" width="7.5" height="4" rx="2" transform="rotate(-45 10 6)"/>'
  var L4 = '<path d="M7 3.5H4.5A1.5 1.5 0 0 0 3 5v6.5A1.5 1.5 0 0 0 4.5 13H11a1.5 1.5 0 0 0 1.5-1.5V9"/><path d="M9.5 2.5h4v4M13.5 2.5l-6 6"/>'
  var L5 = '<circle cx="4.5" cy="11.5" r="2"/><circle cx="11.5" cy="4.5" r="2"/><path d="M6 10l4-4"/>'
  var L6 = '<path d="M6 4.5H5a2.5 2.5 0 0 0 0 5h1M10 4.5h1a2.5 2.5 0 0 1 0 5h-1M6.5 7h3M2.5 13h11"/>'
  ICONS.add('link', [
    m('Maillons diagonaux', L1),
    m('Maillons horizontaux', L2),
    m('Anneaux entrelacés', L3),
    m('Lien externe', L4),
    m('Nœuds reliés fins', L5, thin),
    m('Lien souligné fin', L6, thin),
    m('Maillons diagonaux fins', L1, thin),
    m('Maillons horizontaux fins', L2, thin),
    m('Anneaux gras', L3, bold),
    m('Lien externe gras', L4, bold),
    m('Nœuds reliés gras', L5, bold),
    m('Lien souligné gras', L6, bold),
    m('Maillons pleins', '<path transform="rotate(-45 8 8)" d="M3.9 5.8h2.6a2.2 2.2 0 0 1 0 4.4H3.9a2.2 2.2 0 0 1 0-4.4zM4.3 7.3h1.4a.7.7 0 0 1 0 1.4H4.3a.7.7 0 0 1 0-1.4zM9.5 5.8h2.6a2.2 2.2 0 0 1 0 4.4H9.5a2.2 2.2 0 0 1 0-4.4zM10.3 7.3h1.4a.7.7 0 0 1 0 1.4h-1.4a.7.7 0 0 1 0-1.4z"' + FE + '/>'),
    m('Crochets pleins', '<path d="M4.5 5h2v1.5h-2a1.5 1.5 0 0 0 0 3h2V11h-2a3 3 0 0 1 0-6zM11.5 5h-2v1.5h2a1.5 1.5 0 0 1 0 3h-2V11h2a3 3 0 0 0 0-6z"' + F + '/><path d="M5.8 8h4.4"/>', sol),
    m('Anneau plein', '<path transform="rotate(-45 6 10)" d="M4.3 7.3h3.4a2.7 2.7 0 0 1 0 5.4H4.3a2.7 2.7 0 0 1 0-5.4zM4.6 9.4h2.8a.6.6 0 0 1 0 1.2H4.6a.6.6 0 0 1 0-1.2z"' + FE + '/><rect x="6.25" y="4" width="7.5" height="4" rx="2" transform="rotate(-45 10 6)"/>'),
    m('Boîte pleine et flèche', '<rect x="2.5" y="5.5" width="8" height="8" rx="1.5"' + F + '/><path d="M9.5 2.5h4v4M13.5 2.5l-3 3"/>', sol),
    m('Nœuds teintés', '<circle cx="4.5" cy="11.5" r="2"' + T + '/><circle cx="11.5" cy="4.5" r="2"' + T + '/>' + L5),
    m('Lien surligné', '<rect x="2" y="4" width="12" height="6" rx="3"' + T + '/>' + L6),
    m('Maillons sur pastille', '<rect x="1.5" y="1.5" width="13" height="13" rx="3"' + T + '/>' + L1),
    m('Maillons teintés', '<path d="M6.5 5h-2a3 3 0 0 0 0 6h2zM9.5 5h2a3 3 0 0 1 0 6h-2z"' + T + '/>' + L2),
    m('Maillons carrés', '<rect x="2.25" y="8" width="7.5" height="4" transform="rotate(-45 6 10)"/><rect x="6.25" y="4" width="7.5" height="4" transform="rotate(-45 10 6)"/>', { w: 1.4, j: 'miter', cap: 'square' }),
    m('Lien externe net', '<path d="M7 3.5H3v9.5h9.5V9"/><path d="M9.5 2.5h4v4M13.5 2.5l-6 6"/>', M),
    m('Nœuds carrés', '<path d="M2.5 9.5h4v4h-4zM9.5 2.5h4v4h-4z"/><path d="M6.5 9.5l3-3"/>', M),
    m('Crochets soulignés', '<path d="M6 4.5H3v5h3M10 4.5h3v5h-3M6.5 7h3M2.5 13h11"/>', M)
  ])

  /* ---------- share ---------- */
  var S1 = '<path d="M8 10V2.5M5 5.5l3-3 3 3"/><path d="M2.5 9.5v4h11v-4"/>'
  var S2 = '<circle cx="11.5" cy="4" r="1.8"/><circle cx="4.5" cy="8" r="1.8"/><circle cx="11.5" cy="12" r="1.8"/><path d="M6.1 7.1l3.8-2.2M6.1 8.9l3.8 2.2"/>'
  var S3 = '<path d="M14 2L2 6.9l5 2.1 2.1 5z"/><path d="M14 2L7 9"/>'
  var S4 = '<path d="M9 3l4.5 4L9 11"/><path d="M13.5 7h-6a5 5 0 0 0-5 5v1.5"/>'
  var S5 = '<path d="M5.5 6.5h-1A1.5 1.5 0 0 0 3 8v4.5A1.5 1.5 0 0 0 4.5 14h7a1.5 1.5 0 0 0 1.5-1.5V8a1.5 1.5 0 0 0-1.5-1.5h-1"/><path d="M8 2v8M5.5 4.5L8 2l2.5 2.5"/>'
  var S6 = '<circle cx="8" cy="8" r="1.4"/><path d="M5.5 6a3 3 0 0 0 0 4M10.5 6a3 3 0 0 1 0 4M3.5 4a5.5 5.5 0 0 0 0 8M12.5 4a5.5 5.5 0 0 1 0 8"/>'
  ICONS.add('share', [
    m('Flèche hors du plateau', S1),
    m('Trois nœuds', S2),
    m('Avion en papier', S3),
    m('Flèche de transfert', S4),
    m('Boîte et flèche fines', S5, thin),
    m('Diffusion fine', S6, thin),
    m('Plateau fin', S1, thin),
    m('Trois nœuds fins', S2, thin),
    m('Avion gras', S3, bold),
    m('Transfert gras', S4, bold),
    m('Boîte et flèche grasses', S5, bold),
    m('Diffusion grasse', S6, bold),
    m('Flèche pleine', '<path d="M8 1.5l3.8 3.8H9V10H7V5.3H4.2z"' + F + '/><path d="M2.5 9.5v4h11v-4"/>', sol),
    m('Nœuds pleins', '<circle cx="11.5" cy="4" r="2.2"' + F + '/><circle cx="4.5" cy="8" r="2.2"' + F + '/><circle cx="11.5" cy="12" r="2.2"' + F + '/><path d="M6.1 7.1l3.8-2.2M6.1 8.9l3.8 2.2"/>', sol),
    m('Avion plein', '<path d="M14 2L2 6.9l4.5 1.9z"' + F + '/><path d="M14 2L7.3 9.5 9.1 14z"' + F + '/>'),
    m('Transfert plein', '<path d="M9 2.5L14 7l-5 4.5V9H8a4.5 4.5 0 0 0-4.5 4.5h-1V12A7 7 0 0 1 9 5z"' + F + '/>'),
    m('Boîte teintée', '<rect x="3" y="6.5" width="10" height="7.5" rx="1.5"' + T + '/>' + S5),
    m('Diffusion teintée', '<circle cx="8" cy="8" r="2.6"' + T + '/>' + S6),
    m('Plateau teinté', '<path d="M2.5 9.5h11v4h-11z"' + T + '/>' + S1),
    m('Nœuds teintés', '<circle cx="11.5" cy="4" r="1.8"' + T + '/><circle cx="4.5" cy="8" r="1.8"' + T + '/><circle cx="11.5" cy="12" r="1.8"' + T + '/>' + S2),
    m('Avion anguleux', S3, M),
    m('Flèche brisée', '<path d="M9 3l4.5 4L9 11"/><path d="M13.5 7h-8l-3 3v3"/>', M),
    m('Boîte carrée et flèche', '<path d="M5.5 6.5H3v7h10v-7h-2.5"/><path d="M8 2.5V10M5.5 5L8 2.5 10.5 5"/>', M),
    m('Ondes anguleuses', '<path d="M7 7h2v2H7z"/><path d="M5.5 6l-1 2 1 2M10.5 6l1 2-1 2M4 4L2 8l2 4M12 4l2 4-2 4"/>', { w: 1.4, j: 'miter', cap: 'butt' })
  ])

  /* ---------- cloud ---------- */
  var K = 'M4.5 12.5h7.2a2.8 2.8 0 0 0 .3-5.6A4 4 0 0 0 4.3 7a2.8 2.8 0 0 0 .2 5.5z'
  var K1 = '<path d="' + K + '"/>'
  var K2 = '<path d="M5 12.5h-.5a2.8 2.8 0 0 1-.2-5.5A4 4 0 0 1 12 6.9a2.8 2.8 0 0 1-.5 5.6H11"/><path d="M8 13.5V8.5M6 10.5l2-2 2 2"/>'
  var K3 = '<circle cx="8" cy="8" r="6"/><ellipse cx="8" cy="8" rx="2.6" ry="6"/><path d="M2 8h12"/>'
  var K4 = K1 + '<path d="M6 9.8l1.5 1.4 2.7-2.8"/>'
  var K5 = '<rect x="2.5" y="2.5" width="11" height="4.5" rx="1.2"/><rect x="2.5" y="9" width="11" height="4.5" rx="1.2"/><path d="M5 4.75h.01M5 11.25h.01M8 4.75h3M8 11.25h3"/>'
  var K6 = '<path d="M8 14V5M4.5 8.5L8 5l3.5 3.5M2.5 2.5h11"/>'
  ICONS.add('cloud', [
    m('Nuage', K1),
    m('Nuage et flèche', K2),
    m('Globe', K3),
    m('Nuage synchronisé', K4),
    m('Serveur fin', K5, thin),
    m('Envoi vers le haut fin', K6, thin),
    m('Nuage fin', K1, thin),
    m('Nuage et flèche fins', K2, thin),
    m('Globe gras', '<circle cx="8" cy="8" r="6"/><ellipse cx="8" cy="8" rx="2.4" ry="6"/><path d="M2 8h12"/>', bold),
    m('Nuage synchronisé gras', K4, bold),
    m('Serveur gras', K5, bold),
    m('Envoi gras', K6, bold),
    m('Nuage plein', '<path d="' + K + '"' + F + '/>'),
    m('Nuage plein et flèche', '<path d="' + K + 'M8 7.5l2.6 2.6H8.8v2.4H7.2v-2.4H5.4z"' + FE + '/>'),
    m('Globe plein', '<path d="M2 8a6 6 0 1 0 12 0A6 6 0 1 0 2 8zM5.6 8a2.4 6 0 1 0 4.8 0A2.4 6 0 1 0 5.6 8zM7 8a1 4.6 0 1 0 2 0A1 4.6 0 1 0 7 8z"' + FE + '/>'),
    m('Nuage plein coché', '<path d="' + K + 'M5.5 10.3l2 1.9 3.2-3.3-1-1-2.2 2.3-1-.9z"' + FE + '/>'),
    m('Serveur teinté', '<rect x="2.5" y="2.5" width="11" height="4.5" rx="1.2"' + T + '/><rect x="2.5" y="9" width="11" height="4.5" rx="1.2"' + T + '/>' + K5),
    m('Envoi teinté', '<path d="M4.5 8.5L8 5l3.5 3.5z"' + T + '/>' + K6),
    m('Nuage teinté', '<path d="' + K + '"' + T + '/>' + K1),
    m('Nuage et flèche teintés', '<path d="' + K + '"' + T + '/>' + K2),
    m('Globe losange', '<circle cx="8" cy="8" r="6"/><path d="M8 2L5.5 8 8 14l2.5-6zM2 8h12"/>', M),
    m('Nuage facetté coché', '<path d="M3.5 12.5H12l2-2.2-1.2-3h-1.5L9.8 4H6.2L4.8 7H3.6L2 9.5z"/><path d="M6 9.8l1.5 1.4 2.7-2.8"/>', { w: 1.4, j: 'miter', cap: 'square' }),
    m('Serveur carré', '<path d="M2.5 2.5h11V7h-11zM2.5 9h11v4.5h-11z"/><path d="M4.5 4.75h1M4.5 11.25h1M8 4.75h3M8 11.25h3"/>', { w: 1.4, j: 'miter', cap: 'butt' }),
    m('Envoi anguleux', '<path d="M8 13.5V5.5M4.5 9L8 5.5 11.5 9M2.5 2.5h11"/>', M)
  ])

  /* ---------- retry ---------- */
  var Y1 = '<path d="M13 8a5 5 0 1 1-1.5-3.6"/><path d="M11.8 1.8v2.9H8.9"/>'
  var Y2 = '<path d="M3 8a5 5 0 0 1 8.8-3.2M13 8a5 5 0 0 1-8.8 3.2"/><path d="M11.8 2v2.8H9M4.2 14v-2.8H7"/>'
  var Y3 = '<path d="M3 8a5 5 0 1 0 1.5-3.6"/><path d="M4.2 1.8v2.9h2.9"/>'
  var Y4 = '<path d="M5.5 3L2.5 6l3 3"/><path d="M2.5 6h7a3.5 3.5 0 0 1 0 7H7"/>'
  var Y5 = '<path d="M13 8a5 5 0 1 1-1.8-3.85"/><path d="M12.8 2.5v3.3H9.5z" fill="currentColor"/>'
  var Y6 = '<path d="M3.5 3.5v9"/><path d="M12.5 3.5L6 8l6.5 4.5z"/>'
  ICONS.add('retry', [
    m('Flèche horaire', Y1),
    m('Deux flèches', Y2),
    m('Flèche anti-horaire', Y3),
    m('Crochet retour', Y4),
    m('Pointe pleine fine', Y5, thin),
    m('Recommencer fin', Y6, thin),
    m('Flèche horaire fine', Y1, thin),
    m('Deux flèches fines', Y2, thin),
    m('Anti-horaire grasse', Y3, bold),
    m('Crochet retour gras', Y4, bold),
    m('Pointe pleine grasse', Y5, bold),
    m('Recommencer gras', Y6, bold),
    m('Horaire tête pleine', '<path d="M13 8a5 5 0 1 1-1.6-3.7"/><path d="M12.6 1.6V6H8.2z"' + F + '/>', { w: 1.6 }),
    m('Deux têtes pleines', '<path d="M3 8a5 5 0 0 1 8.4-3.6M13 8a5 5 0 0 1-8.4 3.6"/><path d="M12.4 1.6v4.2H8.2zM3.6 14.4v-4.2h4.2z"' + F + '/>', { w: 1.6 }),
    m('Anti-horaire tête pleine', '<path d="M3 8a5 5 0 1 0 1.6-3.7"/><path d="M3.4 1.6V6h4.4z"' + F + '/>', { w: 1.6 }),
    m('Retour tête pleine', '<path d="M6 2.2L1.8 6 6 9.8z"' + F + '/><path d="M5.5 6h4a3.5 3.5 0 0 1 0 7H7"/>', { w: 1.6 }),
    m('Pointe sur disque', '<circle cx="8" cy="8" r="5"' + T + '/>' + Y5),
    m('Recommencer teinté', '<path d="M12.5 3.5L6 8l6.5 4.5z"' + T + '/>' + Y6),
    m('Horaire sur disque', '<circle cx="8" cy="8" r="5"' + T + '/>' + Y1),
    m('Deux flèches sur disque', '<circle cx="8" cy="8" r="5"' + T + '/>' + Y2),
    m('Boucle carrée', '<path d="M3.5 8V2.5h9V11H6.5"/><path d="M8.5 9l-2 2 2 2"/>', M),
    m('Retour en équerre', '<path d="M5.5 3L2.5 6l3 3"/><path d="M2.5 6h10v7H7"/>', M),
    m('Octogone fléché', '<path d="M13 8v2.1L10.1 13H5.9L3 10.1V5.9L5.9 3h4.2"/><path d="M10.5 1.2L13 3l-2.5 1.8z"' + F + '/>', M),
    m('Rembobiner', '<path d="M3 3.5v9"/><path d="M8.5 3.5L4.5 8l4 4.5zM13.5 3.5L9.5 8l4 4.5z"/>', M)
  ])
})()
