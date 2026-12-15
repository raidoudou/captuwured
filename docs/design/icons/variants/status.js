// Status icons: x, check, plus, warn, info, more — 24 proposals each.
//
// Style index (same number = same treatment/container across the 6 icons,
// so a whole family can be picked at once):
//   01 bare glyph, thin (1.1)          02 bare glyph, regular (1.4)
//   03 bare glyph, bold (1.8–2)        04 bare glyph, sharp (miter + butt)
//   05 circle outline                  06 circle duotone (tinted disc)
//   07 solid circle, knocked-out glyph 08 circle bold outline (1.8)
//   09 rounded square outline          10 rounded square duotone
//   11 solid rounded square, knockout  12 sharp square (miter)
//   13 octagon outline                 14 solid octagon, knockout
//   15 shield outline                  16 seal (8-point badge) duotone
//   17 geometric solid glyph, no frame 18 hairline glyph in corner brackets
//   19 duotone glyph (halo / tint)     20 capsule (pill) outline
//   21 hand-drawn curves               22 thick/thin contrast (calligraphic)
//   23 open ring (gap top-right)       24 diamond outline
// warn's bare family (01–04, 17) is its triangle; more's 17 is three bars.
(() => {
  const n2 = v => +v.toFixed(2)
  const dot = (cx, cy, r) => `<circle cx="${cx}" cy="${cy}" r="${r}" fill="currentColor" stroke="none"/>`
  const sq = (x, y, s) => `<rect x="${x}" y="${y}" width="${s}" height="${s}" fill="currentColor" stroke="none"/>`
  const p = (d, extra = '') => `<path d="${d}"${extra}/>`
  // hole/disc as a path, for evenodd knockouts
  const ho = (cx, cy, r) => `M${n2(cx)} ${n2(cy - r)}a${r} ${r} 0 1 0 0 ${n2(2 * r)}a${r} ${r} 0 1 0 0 ${n2(-2 * r)}z`
  const solid = d => `<path fill="currentColor" stroke="none" fill-rule="evenodd" d="${d}"/>`
  const up = s => `<g transform="translate(0 -.5)">${s}</g>`

  // containers
  const C = '<circle cx="8" cy="8" r="6.5"/>'
  const Cduo = '<circle cx="8" cy="8" r="7" fill="currentColor" fill-opacity=".3" stroke="none"/>'
  const Cbold = '<circle cx="8" cy="8" r="6.1"/>'
  const CP = 'M8 1a7 7 0 1 0 0 14A7 7 0 1 0 8 1z'
  const RS = '<rect x="1.5" y="1.5" width="13" height="13" rx="3"/>'
  const RSduo = '<rect x="1" y="1" width="14" height="14" rx="3.5" fill="currentColor" fill-opacity=".3" stroke="none"/>'
  const RSP = 'M4 1h8a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3H4a3 3 0 0 1-3-3V4a3 3 0 0 1 3-3z'
  const SQ = '<rect x="2" y="2" width="12" height="12"/>'
  const OCT = '<path d="M5.3 1.5h5.4l3.8 3.8v5.4l-3.8 3.8H5.3l-3.8-3.8V5.3z"/>'
  const OCTP = 'M5.1 1h5.8L15 5.1v5.8L10.9 15H5.1L1 10.9V5.1z'
  const SHIELD = '<path d="M8 1.5l5.5 2v4.2c0 3.3-2.3 5.7-5.5 6.8C4.8 13.4 2.5 11 2.5 7.7V3.5z"/>'
  const SEAL = '<path fill="currentColor" fill-opacity=".3" d="M14.8 8L13.17 10.14L12.81 12.81L10.14 13.17L8 14.8L5.86 13.17L3.19 12.81L2.83 10.14L1.2 8L2.83 5.86L3.19 3.19L5.86 2.83L8 1.2L10.14 2.83L12.81 3.19L13.17 5.86Z"/>'
  const BRK = '<path d="M2 5V2h3M11 2h3v3M14 11v3h-3M5 14H2v-3"/>'
  const PILL = '<rect x="1.5" y="4" width="13" height="8" rx="4"/>'
  const RING = '<path d="M10.2 1.9A6.5 6.5 0 1 0 14.3 6.3"/>'
  const DIA = '<path d="M8 1.3L14.7 8 8 14.7 1.3 8z"/>'

  // small glyphs (inside containers)
  const G = {
    x: p('M5.75 5.75l4.5 4.5M10.25 5.75l-4.5 4.5'),
    check: p('M5.2 8.3l1.9 1.9 3.7-4.2'),
    plus: p('M8 5v6M5 8h6'),
    warn: p('M8 4.6v4.1') + dot(8, 11.1, .9),
    info: dot(8, 4.9, .9) + p('M8 7.3v4.2'),
    more: dot(5.2, 8, .85) + dot(8, 8, .85) + dot(10.8, 8, .85),
  }
  // glyphs sized for the capsule
  const GP = {
    x: p('M6.4 6.4l3.2 3.2M9.6 6.4l-3.2 3.2'),
    check: p('M5.9 8.1l1.4 1.4 2.8-3'),
    plus: p('M8 5.9v4.2M5.9 8h4.2'),
    warn: p('M8 5.8v2.6') + dot(8, 10.1, .75),
    info: dot(8, 5.9, .75) + p('M8 7.6v2.6'),
    more: dot(4.8, 8, .9) + dot(8, 8, .9) + dot(11.2, 8, .9),
  }
  // knockouts (evenodd sub-paths)
  const K = {
    x: 'M10.26 4.61L11.39 5.74L9.13 8L11.39 10.26L10.26 11.39L8 9.13L5.74 11.39L4.61 10.26L6.87 8L4.61 5.74L5.74 4.61L8 6.87Z',
    check: 'M3.9 8.3L5 7.2L7 9.2L11 4.8L12.1 5.8L7 11.4Z',
    plus: 'M7.25 4.5h1.5v2.75h2.75v1.5H8.75v2.75h-1.5V8.75H4.5v-1.5h2.75z',
    warn: 'M7.2 4h1.6v5h-1.6z' + ho(8, 11.3, 1),
    info: ho(8, 4.7, 1) + 'M7.2 7h1.6v5.2h-1.6z',
    more: ho(4.9, 8, 1.05) + ho(8, 8, 1.05) + ho(11.1, 8, 1.05),
  }

  // shared container families 05–16, 18, 20, 23, 24
  const fam = k => ({
    f05: { n: 'Dans un cercle', d: C + G[k] },
    f06: { n: 'Cercle duotone', w: 1.5, d: Cduo + G[k] },
    f07: { n: 'Pastille pleine', d: solid(CP + K[k]) },
    f08: { n: 'Cercle épais', w: 1.8, d: Cbold + G[k] },
    f09: { n: 'Carré arrondi', d: RS + G[k] },
    f10: { n: 'Carré duotone', w: 1.5, d: RSduo + G[k] },
    f11: { n: 'Carré plein évidé', d: solid(RSP + K[k]) },
    f12: { n: 'Carré net', j: 'miter', cap: 'butt', d: SQ + G[k] },
    f13: { n: 'Octogone', d: OCT + G[k] },
    f14: { n: 'Octogone plein', d: solid(OCTP + K[k]) },
    f15: { n: 'Écusson', d: SHIELD + up(G[k]) },
    f16: { n: 'Sceau duotone', w: 1.2, d: SEAL + G[k] },
    f18: { n: 'Cadre de visée', w: 1, d: BRK + G[k] },
    f20: { n: 'Capsule', w: 1.3, d: PILL + GP[k] },
    f23: { n: 'Anneau ouvert', d: RING + G[k] },
    f24: { n: 'Losange', w: 1.3, d: DIA + G[k] },
  })
  const list = (k, own) => {
    const f = fam(k)
    return [
      own[0], own[1], own[2], own[3],
      f.f05, f.f06, f.f07, f.f08,
      f.f09, f.f10, f.f11, f.f12,
      f.f13, f.f14, f.f15, f.f16,
      own[4], f.f18, own[5], f.f20,
      own[6], own[7], own[8] || f.f23, f.f24,
    ]
  }

  // ---- x
  ICONS.add('x', list('x', [
    { n: 'Croix fine', w: 1.1, d: p('M4 4l8 8M12 4l-8 8') },
    { n: 'Croix classique', d: p('M3.5 3.5l9 9M12.5 3.5l-9 9') },
    { n: 'Croix grasse', w: 2, d: p('M4.5 4.5l7 7M11.5 4.5l-7 7') },
    { n: 'Croix nette', w: 1.5, j: 'miter', cap: 'butt', d: p('M3.5 3.5l9 9M12.5 3.5l-9 9') },
    { n: 'Croix géométrique', d: solid('M11.36 3.44L12.56 4.64L9.2 8L12.56 11.36L11.36 12.56L8 9.2L4.64 12.56L3.44 11.36L6.8 8L3.44 4.64L4.64 3.44L8 6.8Z') },
    { n: 'Croix à halo', d: p('M4 4l8 8M12 4l-8 8', ' stroke-width="4" stroke-opacity=".25"') + p('M4 4l8 8M12 4l-8 8') },
    { n: 'Croix tracée main', d: p('M4 4.2c2.5 2.2 5.4 5.3 8 7.8M11.8 3.8C9.6 6.4 6.6 9.4 4.2 12') },
    { n: 'Plein et délié', d: p('M4 4l8 8', ' stroke-width="2"') + p('M12 4l-8 8', ' stroke-width="1"') },
  ]))

  // ---- check
  ICONS.add('check', list('check', [
    { n: 'Coche fine', w: 1.1, d: p('M3 8.5l3.5 3.5L13 4.5') },
    { n: 'Coche classique', d: p('M3.5 8.5l3 3 6-7') },
    { n: 'Coche grasse', w: 2, d: p('M4 8.5l2.75 2.75L12 5') },
    { n: 'Coche nette', w: 1.5, j: 'miter', cap: 'butt', d: p('M2.5 8.5l3.5 3.5 7.5-8') },
    { n: 'Coche géométrique', d: solid('M2.5 8.6L3.9 7.2L6.4 9.7L12.1 3.6L13.5 4.9L6.4 12.5Z') },
    { n: 'Coche à halo', d: p('M3.5 8.5l3 3 6-7', ' stroke-width="4" stroke-opacity=".25"') + p('M3.5 8.5l3 3 6-7') },
    { n: 'Coche tracée main', d: p('M3 8.8c1.2.8 2.3 1.9 3.3 3.2C8 8.6 10.2 5.7 13 3.8') },
    { n: 'Plein et délié', d: p('M3.5 8.5l3 3', ' stroke-width="1"') + p('M6.5 11.5l6-7', ' stroke-width="2"') },
    { n: 'Coche qui s’échappe', d: RING + p('M5 8l2.5 2.5L14 3') },
  ]))

  // ---- plus
  ICONS.add('plus', list('plus', [
    { n: 'Plus fin', w: 1.1, d: p('M8 2.5v11M2.5 8h11') },
    { n: 'Plus classique', d: p('M8 3v10M3 8h10') },
    { n: 'Plus gras', w: 2, d: p('M8 3.5v9M3.5 8h9') },
    { n: 'Plus net', w: 1.5, j: 'miter', cap: 'butt', d: p('M8 2.5v11M2.5 8h11') },
    { n: 'Plus géométrique', d: solid('M7.1 2.5h1.8v4.6h4.6v1.8H8.9v4.6H7.1V8.9H2.5V7.1h4.6z') },
    { n: 'Plus à halo', d: p('M8 3v10M3 8h10', ' stroke-width="4" stroke-opacity=".25"') + p('M8 3v10M3 8h10') },
    { n: 'Plus tracé main', d: p('M8.2 3c-.3 3.4-.2 6.7 0 10M3 8.3c3.3-.4 6.7-.3 10-.1') },
    { n: 'Plein et délié', d: p('M8 3v10', ' stroke-width="2"') + p('M3 8h10', ' stroke-width="1"') },
  ]))

  // ---- warn
  const TRI = 'M8 2l6.5 11.5h-13z'
  const TRIR = 'M7 3.7Q8 2 9 3.7L13.6 11.8Q14.5 13.5 12.6 13.5H3.4Q1.5 13.5 2.4 11.8Z'
  ICONS.add('warn', list('warn', [
    { n: 'Triangle fin', w: 1.1, d: p(TRI) + p('M8 6.5v3.2') + dot(8, 11.5, .7) },
    { n: 'Triangle arrondi', d: p(TRIR) + p('M8 6.3v3.2') + dot(8, 11.4, .85) },
    { n: 'Triangle gras', w: 1.8, d: p('M8 2.4l6 10.8H2z') + p('M8 6.4v2.8') + dot(8, 10.9, .95) },
    { n: 'Triangle net', w: 1.4, j: 'miter', cap: 'butt', d: p(TRI) + p('M8 6v3.6') + sq(7.3, 10.7, 1.4) },
    { n: 'Triangle plein évidé', d: solid(TRIR + 'M7.25 5.8h1.5v3.8h-1.5z' + ho(8, 11.5, .9)) },
    { n: 'Triangle duotone', d: p(TRIR, ' fill="currentColor" fill-opacity=".3"') + p('M8 6.3v3.2') + dot(8, 11.4, .85) },
    { n: 'Triangle tracé main', d: p('M8 2.2C9.9 5.6 12 9.4 14 13.3c-4 .3-8.1.3-12 .1C3.9 9.6 5.9 5.8 8 2.2z') + p('M8.1 6.6c-.1 1.1-.1 2.1 0 3.2') + dot(8.1, 11.6, .85) },
    { n: 'Plein et délié', d: p(TRI, ' stroke-width="1"') + p('M8 6.2v3', ' stroke-width="2"') + dot(8, 11.4, 1.05) },
  ]))

  // ---- info
  ICONS.add('info', list('info', [
    { n: 'i à empattements', w: 1.1, d: dot(8, 4.5, .8) + p('M6.5 7H8v5.5M6 12.5h4') },
    { n: 'i simple', w: 1.6, d: dot(8, 4.3, 1) + p('M8 7v5.5') },
    { n: 'i gras', w: 2, d: dot(8, 4.2, 1.2) + p('M8 7.2v5') },
    { n: 'i net', w: 1.5, j: 'miter', cap: 'butt', d: sq(7.25, 3.5, 1.5) + p('M6.5 7H8v5.5M6 12.5h4') },
    { n: 'i géométrique plein', d: solid('M7 2.5h2v2H7z' + 'M6 6.5h3v5h1.5v2h-5v-2H7v-3H6z') },
    { n: 'i à halo', d: '<circle cx="8" cy="4.3" r="2" fill="currentColor" fill-opacity=".25" stroke="none"/>' + dot(8, 4.3, 1) + p('M8 7v5.5', ' stroke-width="4" stroke-opacity=".25"') + p('M8 7v5.5') },
    { n: 'Cercle tracé main', d: p('M8.3 1.6c3.6.1 6.1 2.9 6 6.5-.1 3.5-2.9 6.3-6.4 6.3-3.6 0-6.3-2.9-6.2-6.5C1.8 4.3 4.6 1.5 8.3 1.6z') + p('M7.9 7.3c.2 1.4.1 2.8.1 4.2') + dot(8.1, 4.9, .9) },
    { n: 'Plein et délié', d: p('M8 1.5a6.5 6.5 0 1 0 0 13a6.5 6.5 0 1 0 0-13z', ' stroke-width="1"') + p('M8 7.3v4.3', ' stroke-width="2"') + dot(8, 4.8, 1.1) },
  ]))

  // ---- more
  const ell = (cx, cy, rx, ry) => `<ellipse cx="${cx}" cy="${cy}" rx="${rx}" ry="${ry}" fill="currentColor" stroke="none"/>`
  ICONS.add('more', list('more', [
    { n: 'Points fins', d: dot(3.5, 8, .8) + dot(8, 8, .8) + dot(12.5, 8, .8) },
    { n: 'Points ronds', d: dot(3, 8, 1.1) + dot(8, 8, 1.1) + dot(13, 8, 1.1) },
    { n: 'Points gras', d: dot(3, 8, 1.5) + dot(8, 8, 1.5) + dot(13, 8, 1.5) },
    { n: 'Points carrés', d: sq(2, 7, 2) + sq(7, 7, 2) + sq(12, 7, 2) },
    { n: 'Trois barres', d: solid('M3 3.5h10v1.6H3zM3 7.2h10v1.6H3zM3 10.9h10v1.6H3z') },
    { n: 'Points verticaux duotone', d: [4, 8, 12].map(y => `<circle cx="8" cy="${y}" r="1.9" fill="currentColor" fill-opacity=".25" stroke="none"/>` + dot(8, y, 1)).join('') },
    { n: 'Points tracés main', d: ell(3.4, 8.3, 1.15, .95) + ell(8, 7.8, 1, 1.1) + ell(12.6, 8.2, 1.2, 1) },
    { n: 'Points en crescendo', d: dot(3.5, 8, .7) + dot(7.6, 8, 1) + dot(12.3, 8, 1.35) },
  ]))
})()
