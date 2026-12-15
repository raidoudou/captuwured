// Icônes de l'éditeur : speaker, muted, undo, redo, mark-in, mark-out, crop.
//
// Index de famille (commun aux 7 icônes), k = 0..23 :
//   métaphore m = floor(k / 3)  (8 métaphores par icône, voir le nom de chaque entrée)
//   traitement  = k % 6 :
//     0 fin       (trait 1.1)
//     1 régulier  (trait 1.4)
//     2 gras      (trait 1.8)
//     3 plein     (formes pleines)
//     4 bicolore  (remplissage à 30 % + contour)
//     5 vif       (angles en onglet, bouts droits)
//   Les métaphores paires (m = 0, 2, 4, 6) passent en fin / régulier / gras,
//   les impaires (m = 1, 3, 5, 7) en plein / bicolore / vif.
// Paires : redo = miroir d'undo, mark-out = miroir de mark-in (sauf lettre I -> O),
// muted = même haut-parleur que speaker au même index (croix, barre ou ondes éteintes).
;(function () {
  const P = d => `<path d="${d}"/>`
  const fill = d => `<path d="${d}" fill="currentColor" stroke="none"/>`
  const fillEO = d => `<path d="${d}" fill="currentColor" fill-rule="evenodd" stroke="none"/>`
  const duo = d => `<path d="${d}" fill="currentColor" fill-opacity=".3"/>`
  const duoNS = d => `<path d="${d}" fill="currentColor" fill-opacity=".3" stroke="none"/>`
  const mirror = d => `<g transform="matrix(-1 0 0 1 16 0)">${d}</g>`

  const OUT = [[' fin', 1.1], [' régulier', 1.4], [' gras', 1.8]]
  const pick = (v, t) => (Array.isArray(v) ? v[t] : v)

  // Métaphore paire : { n, o }  (n / o peuvent être des tableaux de 3)
  // Métaphore impaire : { n, s, b, v, sw?, vc? }
  function build(ms) {
    const r = []
    ms.forEach((m, i) => {
      if (i % 2 === 0) {
        OUT.forEach(([sfx, w], t) => r.push({ n: Array.isArray(m.n) ? m.n[t] : m.n + sfx, w, d: pick(m.o, t) }))
      } else {
        const nm = t => (Array.isArray(m.n) ? m.n[t] : m.n + [' plein', ' bicolore', ' vif'][t])
        r.push({ n: nm(0), w: m.sw || 1.4, d: m.s })
        r.push({ n: nm(1), d: m.b })
        r.push({ n: nm(2), j: 'miter', cap: m.vc || 'butt', d: m.v })
      }
    })
    return r
  }
  const mirrorList = (list, over = {}) =>
    list.map((e, k) => (over[k] ? { ...e, ...over[k] } : { ...e, d: mirror(e.d) }))

  // ---------------------------------------------------------------- undo / redo
  const undo = build([
    { n: 'Crochet', o: P('M5.5 3.5l-3 3 3 3') + P('M2.5 6.5h7a3.5 3.5 0 0 1 0 7H6.5') },
    {
      n: 'Crochet à pointe', sw: 1.8,
      s: fill('M2.5 6.5 7 2.5v8z') + P('M7 6.5h3a3.5 3.5 0 0 1 0 7H7.5'),
      b: duo('M2.5 6.5 7 2.5v8z') + P('M7 6.5h3a3.5 3.5 0 0 1 0 7H7.5'),
      v: P('M6 3.5l-3 3 3 3') + P('M3 6.5h10.5v7H7'),
    },
    { n: 'Arc de cercle', o: P('M3.5 8.5a5 5 0 1 0 1.46-3.54L3 6.5') + P('M3 3v3.5h3.5') },
    {
      n: 'Arc à pointe',
      s: P('M4.1 5.9A5.1 5.1 0 1 1 4.9 12.1') + fill('M2 8 2.35 4.1 5.9 7.65z'),
      b: P('M4.1 5.9A5.1 5.1 0 1 1 4.9 12.1') + duo('M2 8 2.35 4.1 5.9 7.65z'),
      v: P('M2 8l2.1-2.1A5.1 5.1 0 1 1 4.9 12.1') + P('M2.35 4.1 2 8l3.9-.35'),
    },
    { n: 'Flèche courbe', o: P('M13.5 13c0-5-3-7.5-10-7.5') + P('M6.5 2.5l-3 3 3 3') },
    {
      n: 'Flèche sur piste',
      s: '<rect x="2" y="11" width="12" height="3" rx="1" fill="currentColor" stroke="none"/>' +
        fill('M2 5.5 6 2.5v6z') + P('M6 5.5h4a2.5 2.5 0 0 1 2.5 2.5v.5'),
      b: '<rect x="2.5" y="11" width="11" height="2.5" rx="1" fill="currentColor" fill-opacity=".3"/>' +
        P('M5.5 3 3 5.5 5.5 8') + P('M3 5.5h7a2.5 2.5 0 0 1 2.5 2.5v.5'),
      v: P('M2 12.5h12M5 11v3M11 11v3') + P('M5.5 3 3 5.5 5.5 8') + P('M3 5.5h9.5V9'),
    },
    {
      n: 'Pastille',
      o: '<circle cx="8" cy="8" r="6.5"/>' + P('M7.5 4.5 5 7l2.5 2.5') + P('M5 7h4a2 2 0 0 1 0 4H7.5'),
    },
    {
      n: 'Flèche coudée',
      s: fill('M1.5 6.5 6.5 2v3H14v9h-3V8H6.5v3z'),
      b: duo('M2 6.5 6.5 2.5V5h7v8.5h-3V8h-4v2.5z'),
      v: P('M13.5 14V6.5H3') + P('M6.5 3 3 6.5 6.5 10'),
    },
  ])
  ICONS.add('undo', undo)
  ICONS.add('redo', mirrorList(undo))

  // ---------------------------------------------------------- mark-in / mark-out
  const markIn = build([
    { n: 'Crochet et flèche', o: P('M6 2.5H3.5v11H6') + P('M7.5 8h6M11 5.5 13.5 8 11 10.5') },
    {
      n: 'Crochet et plage',
      s: fill('M2.5 2.5h4V4H4v8h2.5v1.5h-4z') + '<rect x="7.5" y="5.5" width="6" height="5" rx="1" fill="currentColor" stroke="none"/>',
      b: P('M6.5 2.5h-3v11h3') + '<rect x="6.5" y="5.5" width="7" height="5" rx="1" fill="currentColor" fill-opacity=".3"/>',
      v: P('M6.5 2.5h-3v11h3') + P('M6.5 5.5h7v5h-7'),
    },
    { n: 'Drapeau', o: P('M4.5 13.5v-11') + P('M4.5 3h8l-2 2.5 2 2.5h-8') + P('M2 13.5h12') },
    {
      n: 'Repère triangle',
      s: fill('M4 2h7L4 7.5z') + P('M4 2.7V14') + '<rect x="6.5" y="11" width="7.5" height="2.5" rx="1" fill="currentColor" stroke="none"/>',
      b: duo('M4 2.5h6.5L4 8z') + P('M4 2.5v11') + P('M6.5 12.5h7'),
      v: P('M4 2.5h6.5L4 8z') + P('M4 2.5v11') + P('M6.5 12.5h7'),
    },
    {
      n: 'Lettre I',
      o: '<rect x="2.5" y="2.5" width="11" height="11" rx="2.5"/>' + P('M6 5.5h4M8 5.5v5M6 10.5h4'),
    },
    {
      n: 'Crochet sur piste',
      s: fill('M3 2.5h3.5V4H4.5v8h2v1.5H3z') + '<rect x="7.5" y="6.5" width="6.5" height="3" rx=".75" fill="currentColor" stroke="none"/>',
      b: '<rect x="1.5" y="6" width="13" height="4" rx="1"/>' +
        duoNS('M5 6h8.5a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H5z') + P('M6.5 3H5v10h1.5'),
      v: '<rect x="1.5" y="6" width="13" height="4"/>' + P('M6.5 3H5v10h1.5'),
    },
    {
      n: 'Repère sur règle',
      o: P('M1.5 11.5h13M8 9.5v2M10.5 9.5v2M13 9.5v2') + P('M4.5 2.5v11') + P('M6.5 3.5l2 2-2 2'),
    },
    {
      n: 'Crochet et triangle',
      s: P('M5.5 2.5h-3v11h3') + fill('M7.5 4 13.5 8l-6 4z'),
      b: P('M5.5 2.5h-3v11h3') + duo('M7.5 4.5 13 8l-5.5 3.5z'),
      v: P('M5.5 2.5h-3v11h3') + P('M7.5 4.5 13 8l-5.5 3.5z'),
    },
  ])
  ICONS.add('mark-in', markIn)
  const letterO = '<rect x="2.5" y="2.5" width="11" height="11" rx="2.5"/><ellipse cx="8" cy="8" rx="2.25" ry="2.75"/>'
  ICONS.add('mark-out', mirrorList(markIn, {
    12: { n: 'Lettre O fin', d: letterO },
    13: { n: 'Lettre O régulier', d: letterO },
    14: { n: 'Lettre O gras', d: letterO },
  }))

  // ----------------------------------------------------------------------- crop
  const L2 = P('M4.5 1.5v10h10') + P('M1.5 4.5h10v10')
  const CORNERS = P('M2.5 5.5v-3h3M10.5 2.5h3v3M13.5 10.5v3h-3M5.5 13.5h-3v-3')
  const HANDLES = 'M2 2h3v3H2zM11 2h3v3h-3zM2 11h3v3H2zM11 11h3v3h-3z'
  const MASK = 'M1.5 3h13v10h-13zM4.5 5.5v5h7v-5z'
  ICONS.add('crop', build([
    { n: 'Équerres croisées', o: L2 },
    {
      n: 'Équerres',
      s: fill('M3.5 1.5h2v9h9v2h-11z') + fill('M1.5 3.5h11v11h-2v-9h-9z'),
      b: '<rect x="4.5" y="4.5" width="7" height="7" fill="currentColor" fill-opacity=".3" stroke="none"/>' + L2,
      v: L2, vc: 'square',
    },
    { n: 'Coins de cadre', o: CORNERS },
    {
      n: 'Cadre à poignées',
      s: '<rect x="3.5" y="3.5" width="9" height="9"/>' + fill(HANDLES),
      b: '<rect x="3.5" y="3.5" width="9" height="9" fill="currentColor" fill-opacity=".3"/>' + fill(HANDLES),
      v: P('M3.5 3.5h9v9h-9z') + P(HANDLES),
    },
    { n: 'Viseur', o: CORNERS + P('M8 6v4M6 8h4') },
    {
      n: "Rapport d'aspect",
      s: '<rect x="1.5" y="3.5" width="13" height="9" rx="1.5"/><rect x="5" y="5.5" width="6" height="5" rx=".5" fill="currentColor" stroke="none"/>',
      b: '<rect x="1.5" y="3.5" width="13" height="9" rx="1.5"/><rect x="5" y="5.5" width="6" height="5" rx=".5" fill="currentColor" fill-opacity=".3"/>',
      v: '<rect x="1.5" y="3.5" width="13" height="9"/><rect x="5" y="5.5" width="6" height="5"/>',
    },
    { n: 'Réduire au cadre', o: '<rect x="7" y="7" width="6.5" height="6.5" rx="1"/>' + P('M1.5 1.5l4 4M5.5 2.5v3h-3') },
    {
      n: 'Masque',
      s: fillEO(MASK),
      b: `<path d="${MASK}" fill="currentColor" fill-opacity=".3" fill-rule="evenodd" stroke="none"/>` +
        '<rect x="4.5" y="5.5" width="7" height="5"/>',
      v: P('M1.5 5V3h2.5M12 3h2.5v2M14.5 11v2H12M4 13H1.5v-2') + '<rect x="4.5" y="5.5" width="7" height="5"/>',
    },
  ]))

  // ------------------------------------------------------------ speaker / muted
  const B = 'M1.5 6h2.5l3.5-3v10L4 10H1.5z' // cône classique
  const W1 = 'M9.5 6a3 3 0 0 1 0 4'
  const W2 = 'M11 4.5a5 5 0 0 1 0 7'
  const W3 = 'M12.5 3.5a7 7 0 0 1 0 9'
  const WS = 'M10 5a4 4 0 0 1 0 6'
  const X = P('M10.5 6l4 4M14.5 6l-4 4')
  const SLASH = P('M2 2l12 12')
  const BOX = 'M3 2.5h4A1.5 1.5 0 0 1 8.5 4v8A1.5 1.5 0 0 1 7 13.5H3A1.5 1.5 0 0 1 1.5 12V4A1.5 1.5 0 0 1 3 2.5z' +
    'M5 7.5a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM5 4.5a1 1 0 1 0 0 2 1 1 0 0 0 0-2z'
  const BOXO = '<rect x="1.5" y="2.5" width="7" height="11" rx="1.5"/><circle cx="5" cy="9.5" r="2"/><circle cx="5" cy="5.5" r=".75"/>'
  const BOXD = '<rect x="1.5" y="2.5" width="7" height="11" rx="1.5" fill="currentColor" fill-opacity=".3"/><circle cx="5" cy="9.5" r="2"/><circle cx="5" cy="5.5" r=".75"/>'
  const BOXV = '<rect x="1.5" y="2.5" width="7" height="11"/><circle cx="5" cy="9.5" r="2"/><circle cx="5" cy="5.5" r=".75"/>'
  const BW = P('M10.5 6a3 3 0 0 1 0 4') + P('M12.5 4.5a5 5 0 0 1 0 7')
  const BX = P('M10.5 6.25l3.5 3.5M14 6.25l-3.5 3.5')
  const G = '<rect x="1.5" y="5.5" width="3" height="5"/>' + P('M4.5 5.5l4-3v11l-4-3')
  const R = 'M2.5 5.5h2L8 2.5v11l-3.5-3h-2a1 1 0 0 1-1-1v-3a1 1 0 0 1 1-1z' // cône arrondi
  const RV = 'M1.5 5.5h3l4-3.5v12l-4-3.5h-3z' // cône anguleux
  const NOTE_S = '<circle cx="5" cy="11.5" r="2.25" fill="currentColor" stroke="none"/>' + P('M7.25 11.5V2.5') + fill('M7.25 2.5l5 1.5v3l-5-1.5z')
  const NOTE_B = '<circle cx="5" cy="11.5" r="2.25" fill="currentColor" fill-opacity=".3"/>' + P('M7.25 11.5V2.5') + duo('M7.25 2.5l5 1.5v3l-5-1.5z')
  const NOTE_V = P('M5 9.25 7.25 11.5 5 13.75 2.75 11.5z') + P('M7.25 11.5V2.5l5 1.5v3l-5-1.5')
  const BARS = P('M3 6.5v3M5.5 4v8M8 2.5v11M10.5 5v6M13 6.5v3')
  const FLAT = P('M3 7.5v1M5.5 7.5v1M8 7.5v1M10.5 7.5v1M13 7.5v1')

  ICONS.add('speaker', build([
    {
      n: ['Cône trois ondes', 'Cône deux ondes', 'Cône une onde gras'],
      o: [P(B) + P(W1) + P(W2) + P(W3), P(B) + P(W1) + P(W2), P(B) + P(WS)],
    },
    {
      n: 'Haut-parleur',
      s: fill(B) + P(W1) + P(W2),
      b: duo(B) + P(W1) + P(W2),
      v: P(RV) + P(W1) + P(W2),
    },
    { n: 'Ondes larges', o: P(B) + P(W2) + P(W3) },
    { n: 'Enceinte', s: fillEO(BOX) + BW, b: BOXD + BW, v: BOXV + BW },
    { n: 'Cône géométrique', o: G + P('M11 8h3M10.5 4.5l2-1.5M10.5 11.5l2 1.5') },
    {
      n: ['Cône arrondi plein', 'Cône arrondi bicolore', 'Cône anguleux vif'],
      s: fill(R) + P(W1) + P(W2),
      b: duo(R) + P(W1) + P(W2),
      v: P(RV) + P('M10 6l1 2-1 2M12 4l2 4-2 4'),
    },
    { n: "Forme d'onde", o: BARS },
    { n: 'Note', s: NOTE_S, b: NOTE_B, v: NOTE_V },
  ]))

  ICONS.add('muted', build([
    { n: 'Cône et croix', o: P(B) + X },
    { n: 'Haut-parleur croix', s: fill(B) + X, b: duo(B) + X, v: P(RV) + X },
    { n: 'Ondes barrées', o: P(B) + P(W2) + P(W3) + SLASH },
    { n: 'Enceinte croix', s: fillEO(BOX) + BX, b: BOXD + BX, v: BOXV + BX },
    { n: 'Géométrique et croix', o: G + P('M10.5 6.5l3 3M13.5 6.5l-3 3') },
    {
      n: ['Cône arrondi plein', 'Cône arrondi bicolore', 'Cône anguleux vif'],
      s: fill(R) + X,
      b: duo(R) + X,
      v: P(RV) + X,
    },
    { n: 'Onde à plat', o: FLAT },
    { n: 'Note barrée', s: NOTE_S + SLASH, b: NOTE_B + SLASH, v: NOTE_V + SLASH },
  ]))
})()
