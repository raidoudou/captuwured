// Navigation icons: lib, game, scissors, gear, home, kbd, vid — 24 proposals each.
//
// Style index (same slot = same treatment across the 7 icons, so a whole family can be picked):
//   01–04  Contour fin    — stroke 1.4, round joins/caps
//   05–08  Contour épais  — stroke 1.8, round
//   09–12  Plein          — solid fills (evenodd cut-outs), no outline
//   13–16  Deux tons      — stroke 1.4 + fill-opacity .3 inside
//   17–20  Angles vifs    — stroke 1.5, miter joins, square (sometimes butt) caps, no radii
//   21–24  Géométrique    — stroke 1.2, pure circles/rects, light
// Metaphors rotate inside each icon: slot k uses metaphor A–F as
//   A: 01 07 13 19   B: 02 08 14 20   C: 03 09 15 21   D: 04 10 16 22   E: 05 11 17 23   F: 06 12 18 24
// lib   A grille · B clips empilés · C pellicule · D étagère/livres · E liste · F dossier/archive
// game  A manette · B manette à sticks · C joystick · D croix · E boutons/dé · F console portable
// scissors A ciseaux · B ciseaux verticaux · C clip scindé · D cutter · E poignées in/out · F ciseaux + pointillé
// gear  A rouage 8 dents · B rouage fin/rayons · C curseurs · D clé · E rouage 6 dents/écrou · F interrupteurs
// home  A maison · B maison à porte · C toit + murs · D fenêtre d'appli · E info · F maison Fluent
// kbd   A clavier · B touche · C combinaison · D touches séparées · E touche éclair · F flèches
// vid   A caméscope · B point REC · C clap · D écran + REC · E viseur · F caméra à bobines
;(() => {
  const S = 'fill="currentColor" stroke="none"'
  const T = 'fill="currentColor" fill-opacity=".3"'
  const TN = 'fill="currentColor" fill-opacity=".3" stroke="none"'
  const B = 1.8, G = 1.2
  const SH = { w: 1.5, j: 'miter', cap: 'square' }

  // Gears (computed, centre 8,8)
  const G8 = 'M6.73 3.27L6.98 1.58L9.02 1.58L9.27 3.27A4.9 4.9 0 0 1 10.45 3.76L11.82 2.74L13.26 4.18L12.24 5.55A4.9 4.9 0 0 1 12.73 6.73L14.42 6.98L14.42 9.02L12.73 9.27A4.9 4.9 0 0 1 12.24 10.45L13.26 11.82L11.82 13.26L10.45 12.24A4.9 4.9 0 0 1 9.27 12.73L9.02 14.42L6.98 14.42L6.73 12.73A4.9 4.9 0 0 1 5.55 12.24L4.18 13.26L2.74 11.82L3.76 10.45A4.9 4.9 0 0 1 3.27 9.27L1.58 9.02L1.58 6.98L3.27 6.73A4.9 4.9 0 0 1 3.76 5.55L2.74 4.18L4.18 2.74L5.55 3.76A4.9 4.9 0 0 1 6.73 3.27z'
  const G8B = 'M6.73 3.58L6.94 1.99L9.06 1.99L9.27 3.58A4.6 4.6 0 0 1 10.23 3.98L11.5 3L13 4.5L12.02 5.77A4.6 4.6 0 0 1 12.42 6.73L14.01 6.94L14.01 9.06L12.42 9.27A4.6 4.6 0 0 1 12.02 10.23L13 11.5L11.5 13L10.23 12.02A4.6 4.6 0 0 1 9.27 12.42L9.06 14.01L6.94 14.01L6.73 12.42A4.6 4.6 0 0 1 5.77 12.02L4.5 13L3 11.5L3.98 10.23A4.6 4.6 0 0 1 3.58 9.27L1.99 9.06L1.99 6.94L3.58 6.73A4.6 4.6 0 0 1 3.98 5.77L3 4.5L4.5 3L5.77 3.98A4.6 4.6 0 0 1 6.73 3.58z'
  const G6 = 'M6.36 3.49L6.54 1.67L9.46 1.67L9.64 3.49A4.8 4.8 0 0 1 11.09 4.32L12.75 3.57L14.22 6.1L12.73 7.17A4.8 4.8 0 0 1 12.73 8.83L14.22 9.9L12.75 12.43L11.09 11.68A4.8 4.8 0 0 1 9.64 12.51L9.46 14.33L6.54 14.33L6.36 12.51A4.8 4.8 0 0 1 4.91 11.68L3.25 12.43L1.78 9.9L3.27 8.83A4.8 4.8 0 0 1 3.27 7.17L1.78 6.1L3.25 3.57L4.91 4.32A4.8 4.8 0 0 1 6.36 3.49z'
  const G6B = 'M6.39 3.8L6.52 2.08L9.48 2.08L9.61 3.8A4.5 4.5 0 0 1 10.83 4.5L12.39 3.76L13.86 6.32L12.44 7.3A4.5 4.5 0 0 1 12.44 8.7L13.86 9.68L12.39 12.24L10.83 11.5A4.5 4.5 0 0 1 9.61 12.2L9.48 13.92L6.52 13.92L6.39 12.2A4.5 4.5 0 0 1 5.17 11.5L3.61 12.24L2.14 9.68L3.56 8.7A4.5 4.5 0 0 1 3.56 7.3L2.14 6.32L3.61 3.76L5.17 4.5A4.5 4.5 0 0 1 6.39 3.8z'
  const G8S = 'M6.88 3.13L6.54 1.67L9.46 1.67L9.12 3.13A5 5 0 0 1 10.65 3.76L11.44 2.49L13.51 4.56L12.24 5.35A5 5 0 0 1 12.87 6.88L14.33 6.54L14.33 9.46L12.87 9.12A5 5 0 0 1 12.24 10.65L13.51 11.44L11.44 13.51L10.65 12.24A5 5 0 0 1 9.12 12.87L9.46 14.33L6.54 14.33L6.88 12.87A5 5 0 0 1 5.35 12.24L4.56 13.51L2.49 11.44L3.76 10.65A5 5 0 0 1 3.13 9.12L1.67 9.46L1.67 6.54L3.13 6.88A5 5 0 0 1 3.76 5.35L2.49 4.56L4.56 2.49L5.35 3.76A5 5 0 0 1 6.88 3.13z'
  const G10 = 'M7.01 2.9L7.21 1.55L8.79 1.55L8.99 2.9A5.2 5.2 0 0 1 10.2 3.29L11.15 2.31L12.43 3.25L11.8 4.45A5.2 5.2 0 0 1 12.55 5.48L13.89 5.25L14.38 6.76L13.16 7.37A5.2 5.2 0 0 1 13.16 8.63L14.38 9.24L13.89 10.75L12.55 10.52A5.2 5.2 0 0 1 11.8 11.55L12.43 12.75L11.15 13.69L10.2 12.71A5.2 5.2 0 0 1 8.99 13.1L8.79 14.45L7.21 14.45L7.01 13.1A5.2 5.2 0 0 1 5.8 12.71L4.85 13.69L3.57 12.75L4.2 11.55A5.2 5.2 0 0 1 3.45 10.52L2.11 10.75L1.62 9.24L2.84 8.63A5.2 5.2 0 0 1 2.84 7.37L1.62 6.76L2.11 5.25L3.45 5.48A5.2 5.2 0 0 1 4.2 4.45L3.57 3.25L4.85 2.31L5.8 3.29A5.2 5.2 0 0 1 7.01 2.9z'
  const HOLE = r => `M8 ${8 - r}a${r} ${r} 0 1 0 0 ${2 * r}a${r} ${r} 0 1 0 0 ${-2 * r}z`
  // Wrench (Lucide wrench scaled to 16)
  const WR = 'M9.8 4.2a.67.67 0 0 0 0 .93l1.07 1.07a.67.67 0 0 0 .93 0l2.51-2.51a4 4 0 0 1-5.29 5.29l-4.61 4.61a1.41 1.41 0 0 1-2-2l4.61-4.61a4 4 0 0 1 5.29-5.29l-2.51 2.51z'
  // Gamepads
  const PA = 'M4.5 4h7a3 3 0 0 1 3 3.2l-.4 3.2a1.6 1.6 0 0 1-2.8.8L9.8 9.5H6.2l-1.5 1.7a1.6 1.6 0 0 1-2.8-.8l-.4-3.2a3 3 0 0 1 3-3.2z'
  const PB = 'M5.2 4h5.6c1.8 0 2.8 1.2 3.1 3l.45 3.9c.2 1.4-1.4 2.2-2.4 1.2L10.4 10.5H5.6L4.05 12.1c-1 1-2.6.2-2.4-1.2L2.1 7C2.4 5.2 3.4 4 5.2 4z'
  // Houses
  const HA = 'M2.5 6.7L8 2l5.5 4.7V13a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1z'
  const HF = 'M2 6.9a1 1 0 0 1 .37-.78l5-4.1a1 1 0 0 1 1.26 0l5 4.1a1 1 0 0 1 .37.78v5.6a1.5 1.5 0 0 1-1.5 1.5h-3v-3.5a1.5 1.5 0 0 0-3 0V14h-3A1.5 1.5 0 0 1 2 12.5z'
  const DOOR = 'M6.5 14v-3.5a1 1 0 0 1 1-1h1a1 1 0 0 1 1 1V14'

  ICONS.add('lib', [
    { n: 'Grille 2×2', d: '<rect x="2" y="2" width="5" height="5" rx="1"/><rect x="9" y="2" width="5" height="5" rx="1"/><rect x="2" y="9" width="5" height="5" rx="1"/><rect x="9" y="9" width="5" height="5" rx="1"/>' },
    { n: 'Clips empilés', d: '<rect x="1.5" y="5" width="10" height="8.5" rx="1.2"/><path d="M3.5 3h9a1.5 1.5 0 0 1 1.5 1.5V11"/><path d="M5.5 7.45v3.6l3.1-1.8z" ' + S + '/>' },
    { n: 'Pellicule verticale', d: '<rect x="2.5" y="1.5" width="11" height="13" rx="1"/><path d="M5.5 1.5v13M10.5 1.5v13M5.5 8h5"/><path ' + S + ' d="M3.5 3.5h1v1h-1zM3.5 7.5h1v1h-1zM3.5 11.5h1v1h-1zM11.5 3.5h1v1h-1zM11.5 7.5h1v1h-1zM11.5 11.5h1v1h-1z"/>' },
    { n: 'Étagère de boîtiers', d: '<rect x="1.5" y="2" width="3" height="10.5" rx=".6"/><rect x="5.5" y="2" width="3" height="10.5" rx=".6"/><path d="M9.9 3.3l2.4-.6 1.9 9.2-2.4.6z"/><path d="M1.5 14.5h13"/>' },
    { n: 'Liste à vignettes', w: B, d: '<rect x="1.8" y="2.5" width="4.5" height="4" rx=".8"/><rect x="1.8" y="9.5" width="4.5" height="4" rx=".8"/><path d="M8.8 4.5H14M8.8 11.5H14"/>' },
    { n: 'Dossier vidéo', w: B, d: '<path d="M2.5 3.5h3.3l1.5 1.5h6.2a1 1 0 0 1 1 1v6.5a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1v-8a1 1 0 0 1 1-1z"/><path d="M6.8 7.4v3.3l2.9-1.65z" ' + S + '/>' },
    { n: 'Mosaïque 3 tuiles', w: B, d: '<rect x="2" y="2" width="5" height="12" rx="1.2"/><rect x="9" y="2" width="5" height="5" rx="1.2"/><rect x="9" y="9" width="5" height="5" rx="1.2"/>' },
    { n: 'Pile de cartes', w: B, d: '<rect x="2" y="6.5" width="12" height="7" rx="1.2"/><path d="M3.8 4.2h8.4M5.6 2h4.8"/>' },
    { n: 'Pellicule pleine', d: '<path fill-rule="evenodd" ' + S + ' d="M3.5 1.5h9a1 1 0 0 1 1 1v11a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1v-11a1 1 0 0 1 1-1zM3.8 3.3v1.4h1.4V3.3zM3.8 7.3v1.4h1.4V7.3zM3.8 11.3v1.4h1.4v-1.4zM10.8 3.3v1.4h1.4V3.3zM10.8 7.3v1.4h1.4V7.3zM10.8 11.3v1.4h1.4v-1.4zM6.5 3v4.3h3V3zM6.5 8.7V13h3V8.7z"/>' },
    { n: 'Boîtiers pleins', d: '<g ' + S + '><rect x="1.5" y="2" width="3.2" height="10.5" rx=".6"/><rect x="5.7" y="2" width="3.2" height="10.5" rx=".6"/><path d="M9.8 3.1l2.6-.6 2.1 9.6-2.6.6z"/><rect x="1.5" y="13.5" width="13" height="1.2" rx=".6"/></g>' },
    { n: 'Liste pleine', d: '<g ' + S + '><rect x="1.5" y="2" width="4" height="3" rx=".6"/><rect x="1.5" y="6.5" width="4" height="3" rx=".6"/><rect x="1.5" y="11" width="4" height="3" rx=".6"/><rect x="7" y="2.8" width="7.5" height="1.4" rx=".7"/><rect x="7" y="7.3" width="7.5" height="1.4" rx=".7"/><rect x="7" y="11.8" width="5.5" height="1.4" rx=".7"/></g>' },
    { n: 'Dossier plein ajouré', d: '<path fill-rule="evenodd" ' + S + ' d="M2.5 3.5h3.3l1.5 1.5h6.2a1 1 0 0 1 1 1v6.5a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1v-8a1 1 0 0 1 1-1zM6.8 7.4v3.3l2.9-1.65z"/>' },
    { n: 'Grille deux tons', d: '<rect x="2" y="2" width="5" height="5" rx="1" ' + T + '/><rect x="9" y="2" width="5" height="5" rx="1"/><rect x="2" y="9" width="5" height="5" rx="1"/><rect x="9" y="9" width="5" height="5" rx="1" ' + T + '/>' },
    { n: 'Pile teintée', d: '<rect x="1.5" y="5" width="10" height="8.5" rx="1.2" ' + T + '/><path d="M3.5 3h9a1.5 1.5 0 0 1 1.5 1.5V11"/><path d="M5.5 7.45v3.6l3.1-1.8z" ' + S + '/>' },
    { n: 'Pellicule teintée', d: '<rect x="1.5" y="5" width="13" height="6" ' + TN + '/><rect x="1.5" y="2" width="13" height="12" rx="1"/><path d="M1.5 5h13M1.5 11h13M8 5v6"/><path ' + S + ' d="M3.5 3h1v1h-1zM7.5 3h1v1h-1zM11.5 3h1v1h-1zM3.5 12h1v1h-1zM7.5 12h1v1h-1zM11.5 12h1v1h-1z"/>' },
    { n: 'Rayonnage teinté', d: '<rect x="1.5" y="2" width="3" height="10.5" rx=".6"/><rect x="5.5" y="2" width="3" height="10.5" rx=".6" ' + T + '/><path d="M9.9 3.3l2.4-.6 1.9 9.2-2.4.6z"/><path d="M1.5 14.5h13"/>' },
    { n: 'Liste à angles vifs', ...SH, d: '<rect x="2" y="2.5" width="3.5" height="2"/><rect x="2" y="7" width="3.5" height="2"/><rect x="2" y="11.5" width="3.5" height="2"/><path d="M8.25 3.5h5.5M8.25 8h5.5M8.25 12.5h3.5"/>' },
    { n: 'Dossier anguleux', ...SH, d: '<path d="M1.5 3h4.5l1.5 1.5h7V13h-13z"/><path d="M6.5 6.85v3.8l3.3-1.9z" ' + S + '/>' },
    { n: 'Grille vive, case pleine', ...SH, d: '<rect x="2" y="2" width="5" height="5" fill="currentColor"/><rect x="9" y="2" width="5" height="5"/><rect x="2" y="9" width="5" height="5"/><rect x="9" y="9" width="5" height="5"/>' },
    { n: 'Cadres décalés', ...SH, d: '<rect x="1.5" y="5" width="9.5" height="9.5"/><path d="M4.5 5V2h10v9.5H11"/><path d="M4.8 7.45v4.5l3.8-2.25z" ' + S + '/>' },
    { n: 'Bobine de film', w: G, d: '<circle cx="8" cy="8" r="6.3"/><circle cx="8" cy="8" r=".9"/><circle cx="8" cy="4.6" r="1.3"/><circle cx="8" cy="11.4" r="1.3"/><circle cx="4.6" cy="8" r="1.3"/><circle cx="11.4" cy="8" r="1.3"/>' },
    { n: 'Livres rangés', w: G, d: '<rect x="2" y="2.5" width="2.8" height="10.5"/><rect x="5.8" y="4.5" width="2.8" height="8.5"/><path d="M9.6 4.1l2.5-.6 2.2 9.3-2.5.6z"/><path d="M1.5 14.5h13M2 5h2.8M5.8 6.8h2.8"/>' },
    { n: 'Liste à pastilles', w: G, d: '<circle cx="3.5" cy="3.5" r="1.5"/><circle cx="3.5" cy="8" r="1.5"/><circle cx="3.5" cy="12.5" r="1.5"/><path d="M7 3.5h7M7 8h7M7 12.5h4.5"/>' },
    { n: 'Boîte d’archives', w: G, d: '<rect x="1.5" y="2.5" width="13" height="3.5" rx=".8"/><path d="M2.5 6v6.5a1 1 0 0 0 1 1h9a1 1 0 0 0 1-1V6M6.5 8.5h3"/>' },
  ])

  ICONS.add('game', [
    { n: 'Manette classique', d: '<path d="' + PA + '"/><path d="M5 5.9v2.2M3.9 7h2.2M10.6 7h.01M12.1 7h.01"/>' },
    { n: 'Manette à sticks', d: '<path d="' + PB + '"/><circle cx="5.4" cy="7.2" r="1.1"/><circle cx="10.6" cy="7.2" r="1.1"/>' },
    { n: 'Joystick arcade', d: '<circle cx="8" cy="3.8" r="2.1"/><path d="M8 5.9V10"/><rect x="2.5" y="10" width="11" height="4" rx="1.2"/>' },
    { n: 'Croix directionnelle', d: '<path d="M6 1.5h4V6h4.5v4H10v4.5H6V10H1.5V6H6z"/><path d="M8 8h.01"/>' },
    { n: 'Boutons ABXY', w: B, d: '<circle cx="8" cy="3.8" r="1.8"/><circle cx="8" cy="12.2" r="1.8"/><circle cx="3.8" cy="8" r="1.8"/><circle cx="12.2" cy="8" r="1.8"/>' },
    { n: 'Console portable', w: B, d: '<rect x="3" y="2" width="10" height="12" rx="1.6"/><rect x="5.5" y="4" width="5" height="3.5" rx=".4"/><path d="M6.2 10v1.8M5.3 10.9h1.8M9.8 11.6h.01M11 10.2h.01"/>' },
    { n: 'Manette épaisse', w: B, d: '<path d="' + PA + '"/><path d="M5 6v2M4 7h2M10.7 6.2h.01M12.1 7.8h.01"/>' },
    { n: 'Sticks épais', w: B, d: '<path d="' + PB + '"/><circle cx="5.4" cy="7.2" r=".9"/><circle cx="10.6" cy="7.2" r=".9"/>' },
    { n: 'Joystick plein', d: '<g ' + S + '><circle cx="8" cy="3.8" r="2.3"/><rect x="7.25" y="5" width="1.5" height="6"/><rect x="2.5" y="10" width="11" height="4.5" rx="1.2"/></g>' },
    { n: 'Croix pleine biseautée', d: '<path fill-rule="evenodd" ' + S + ' d="M6.2 1.5h3.6l.7.7v3.3h3.3l.7.7v3.6l-.7.7h-3.3v3.3l-.7.7H6.2l-.7-.7v-3.3H2.2l-.7-.7V6.2l.7-.7h3.3V2.2zM8 6.8a1.2 1.2 0 1 0 0 2.4a1.2 1.2 0 1 0 0-2.4z"/>' },
    { n: 'Boutons pleins', d: '<g ' + S + '><circle cx="8" cy="3.6" r="1.9"/><circle cx="8" cy="12.4" r="1.9"/><circle cx="3.6" cy="8" r="1.9"/><circle cx="12.4" cy="8" r="1.9"/></g>' },
    { n: 'Portable pleine', d: '<path fill-rule="evenodd" ' + S + ' d="M5 1.5h6a1.5 1.5 0 0 1 1.5 1.5v10a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 13V3A1.5 1.5 0 0 1 5 1.5zM5.2 3.3h5.6v4.2H5.2zM5.9 9.5h1v1h1v1h-1v1h-1v-1h-1v-1h1zM10.2 10.1a.9.9 0 1 0 0 1.8a.9.9 0 1 0 0-1.8z"/>' },
    { n: 'Manette teintée', d: '<path d="' + PA + '" ' + T + '/><path d="M5 5.9v2.2M3.9 7h2.2M10.6 7h.01M12.1 7h.01"/>' },
    { n: 'Sticks teintés', d: '<path d="' + PB + '" ' + T + '/><circle cx="5.4" cy="7.2" r="1.1"/><circle cx="10.6" cy="7.2" r="1.1"/>' },
    { n: 'Joystick teinté', d: '<circle cx="8" cy="3.8" r="2.1" ' + T + '/><path d="M8 5.9V10"/><rect x="2.5" y="10" width="11" height="4" rx="1.2" ' + T + '/>' },
    { n: 'Croix teintée', d: '<path d="M6 1.5h4V6h4.5v4H10v4.5H6V10H1.5V6H6z" ' + T + '/><path d="M8 8h.01"/>' },
    { n: 'Boutons carrés', ...SH, d: '<rect x="6.5" y="2" width="3" height="3"/><rect x="6.5" y="11" width="3" height="3"/><rect x="2" y="6.5" width="3" height="3"/><rect x="11" y="6.5" width="3" height="3"/>' },
    { n: 'Portable anguleuse', ...SH, d: '<rect x="3.5" y="1.5" width="9" height="13"/><rect x="5.5" y="3.5" width="5" height="4"/><path d="M6.5 9.9v2.2M5.4 11h2.2M10.3 11h.01"/>' },
    { n: 'Manette polygonale', ...SH, d: '<path d="M4.5 4h7L14 7.5V12h-2L10 9.5H6L4 12H2V7.5z"/><path d="M5.2 6.25v2M4.2 7.25h2M10.5 6.5h.01M12 8h.01"/>' },
    { n: 'Sticks à facettes', ...SH, d: '<path d="M4 3.5h8l2 3v6h-2.5L10 10.5H6l-1.5 2H2v-6z"/><rect x="4.5" y="6" width="2" height="2"/><rect x="9.5" y="6" width="2" height="2"/>' },
    { n: 'Levier géométrique', w: G, d: '<circle cx="8" cy="4.2" r="2.5"/><path d="M8 6.7v3.8"/><rect x="2.5" y="10.5" width="11" height="3.5" rx="1.75"/>' },
    { n: 'Croix dans le cercle', w: G, d: '<circle cx="8" cy="8" r="6.3"/><path d="M6.75 3.5h2.5v3.25h3.25v2.5H9.25v3.25h-2.5V9.25H3.5v-2.5h3.25z"/>' },
    { n: 'Dé à jouer', w: G, d: '<rect x="2" y="2" width="12" height="12" rx="2.5"/><g ' + S + '><circle cx="5.3" cy="5.3" r="1"/><circle cx="10.7" cy="5.3" r="1"/><circle cx="8" cy="8" r="1"/><circle cx="5.3" cy="10.7" r="1"/><circle cx="10.7" cy="10.7" r="1"/></g>' },
    { n: 'Portable géométrique', w: G, d: '<rect x="4" y="1.5" width="8" height="13" rx="2"/><circle cx="8" cy="5.5" r="2.2"/><circle cx="6.2" cy="11" r=".9"/><circle cx="9.8" cy="11" r=".9"/>' },
  ])

  ICONS.add('scissors', [
    { n: 'Ciseaux ouverts', d: '<circle cx="4.2" cy="4.3" r="2.2"/><circle cx="4.2" cy="11.7" r="2.2"/><path d="M6.1 5.5L14 12.3M6.1 10.5L14 3.7"/>' },
    { n: 'Ciseaux verticaux', d: '<circle cx="4.5" cy="11.8" r="2.2"/><circle cx="11.5" cy="11.8" r="2.2"/><path d="M5.6 9.9L10.4 1.8M10.4 9.9L5.6 1.8"/>' },
    { n: 'Clip scindé', d: '<rect x="1.5" y="4.5" width="4.5" height="7" rx="1"/><rect x="10" y="4.5" width="4.5" height="7" rx="1"/><path d="M8 1.5v2M8 7v2M8 12.5v2"/>' },
    { n: 'Cutter', d: '<path d="M2 11.5l4.8-4.8 2.5 2.5L4.5 14z"/><path d="M6.8 6.7L14 2l-4.7 7.2"/>' },
    { n: 'Poignées de découpe', w: B, d: '<path d="M4.5 2.5H3.2A1.2 1.2 0 0 0 2 3.7v8.6a1.2 1.2 0 0 0 1.2 1.2h1.3M11.5 2.5h1.3A1.2 1.2 0 0 1 14 3.7v8.6a1.2 1.2 0 0 1-1.2 1.2h-1.3"/><path d="M6.6 5.6v4.8L10.2 8z" ' + S + '/>' },
    { n: 'Couper le pointillé', w: B, d: '<circle cx="3.7" cy="3.7" r="1.5"/><circle cx="3.7" cy="8.5" r="1.5"/><path d="M5 4.5L13.5 9M5 7.7L13.5 3.2M2.2 13.2h2M7 13.2h2M11.8 13.2h2"/>' },
    { n: 'Ciseaux épais', w: B, d: '<circle cx="4.2" cy="4.4" r="2"/><circle cx="4.2" cy="11.6" r="2"/><path d="M5.9 5.6L14 12.3M5.9 10.4L14 3.7"/>' },
    { n: 'Ciseaux droits épais', w: B, d: '<circle cx="4.6" cy="11.5" r="2"/><circle cx="11.4" cy="11.5" r="2"/><path d="M5.6 9.8L10.4 2M10.4 9.8L5.6 2"/>' },
    { n: 'Segments pleins', d: '<g ' + S + '><rect x="1.5" y="4.5" width="5" height="7" rx="1"/><rect x="9.5" y="4.5" width="5" height="7" rx="1"/></g><path d="M8 1.5v2M8 7v2M8 12.5v2"/>' },
    { n: 'Cutter plein', d: '<g ' + S + '><path d="M1.5 11.8l4.9-4.9 2.7 2.7-4.9 4.9z"/><path d="M7.3 6.2L14.5 1.5l-4.7 7.2z"/></g>' },
    { n: 'Crochets pleins', d: '<g ' + S + '><path d="M1.5 2.5h3V4H3v8h1.5v1.5h-3z"/><path d="M14.5 2.5h-3V4H13v8h-1.5v1.5h3z"/><rect x="5.8" y="5" width="4.4" height="6" rx=".8"/></g>' },
    { n: 'Ciseaux pleins', d: '<g ' + S + '><path fill-rule="evenodd" d="M4.2 1.8a2.5 2.5 0 1 0 0 5a2.5 2.5 0 1 0 0-5zm0 1.4a1.1 1.1 0 1 1 0 2.2a1.1 1.1 0 1 1 0-2.2z"/><path fill-rule="evenodd" d="M4.2 9.2a2.5 2.5 0 1 0 0 5a2.5 2.5 0 1 0 0-5zm0 1.4a1.1 1.1 0 1 1 0 2.2a1.1 1.1 0 1 1 0-2.2z"/><path d="M5.9 5.1l1-1.1 7.4 8.4z"/><path d="M5.9 10.9l1 1.1 7.4-8.4z"/></g>' },
    { n: 'Ciseaux teintés', d: '<circle cx="4.2" cy="4.3" r="2.2" ' + T + '/><circle cx="4.2" cy="11.7" r="2.2" ' + T + '/><path d="M6.1 5.5L14 12.3M6.1 10.5L14 3.7"/>' },
    { n: 'Ciseaux droits teintés', d: '<circle cx="4.5" cy="11.8" r="2.2" ' + T + '/><circle cx="11.5" cy="11.8" r="2.2" ' + T + '/><path d="M5.6 9.9L10.4 1.8M10.4 9.9L5.6 1.8"/>' },
    { n: 'Clip scindé teinté', d: '<rect x="1.5" y="4.5" width="4.5" height="7" rx="1" ' + T + '/><rect x="10" y="4.5" width="4.5" height="7" rx="1" ' + T + '/><path d="M8 1.5v2M8 7v2M8 12.5v2"/>' },
    { n: 'Cutter teinté', d: '<path d="M2 11.5l4.8-4.8 2.5 2.5L4.5 14z" ' + T + '/><path d="M6.8 6.7L14 2l-4.7 7.2"/>' },
    { n: 'Crochets vifs', ...SH, d: '<path d="M4.5 2.5H2v11h2.5M11.5 2.5H14v11h-2.5"/><path d="M6.5 5.2v5.6L10.5 8z"/>' },
    { n: 'Ciseaux et tracé', ...SH, d: '<rect x="1.5" y="2" width="3" height="3"/><rect x="1.5" y="7.5" width="3" height="3"/><path d="M4.5 5L13.5 9.5M4.5 7.5L13.5 3M2.25 13.5h1.5M7.25 13.5h1.5M12.25 13.5h1.5"/>' },
    { n: 'Ciseaux à losanges', w: 1.5, j: 'miter', cap: 'butt', d: '<path d="M4.3 2.2l2.1 2.1-2.1 2.1-2.1-2.1zM4.3 9.6l2.1 2.1-2.1 2.1-2.1-2.1z"/><path d="M6.4 4.3L14 11.7M6.4 11.7L14 4.3"/>' },
    { n: 'Ciseaux droits carrés', ...SH, d: '<rect x="2.5" y="10" width="3.5" height="3.5"/><rect x="10" y="10" width="3.5" height="3.5"/><path d="M5.5 10l5-7.75M10.5 10l-5-7.75"/>' },
    { n: 'Pellicule tranchée', w: G, d: '<path d="M1.5 4.5h6L6 11.5H1.5zM14.5 4.5H10l-1.5 7h6z"/><path d="M3 6.5h.01M3 9.5h.01M13 6.5h.01M13 9.5h.01"/>' },
    { n: 'Lame de cutter', w: G, d: '<path d="M1.5 11.5l3-7h10v7z"/><path d="M7.5 8h4"/>' },
    { n: 'Plage in/out', w: G, d: '<path d="M4.5 2v12M11.5 2v12M1.5 8h3M11.5 8h3"/><rect x="4.5" y="5" width="7" height="6" ' + T + '/>' },
    { n: 'Ciseaux à pivot', w: G, d: '<circle cx="4" cy="4" r="2"/><circle cx="4" cy="12" r="2"/><path d="M5.8 4.9L14 11.6M5.8 11.1L14 4.4"/><circle cx="9.6" cy="8" r=".75" ' + S + '/>' },
  ])

  ICONS.add('gear', [
    { n: 'Rouage 8 dents', d: '<path d="' + G8 + '"/><circle cx="8" cy="8" r="2.2"/>' },
    { n: 'Rouage fin 10 dents', d: '<path d="' + G10 + '"/><circle cx="8" cy="8" r="2"/>' },
    { n: 'Curseurs', d: '<path d="M2 4.5h1.5M7.5 4.5H14M2 11.5h6.5M12.5 11.5H14"/><circle cx="5.5" cy="4.5" r="2"/><circle cx="10.5" cy="11.5" r="2"/>' },
    { n: 'Clé de réglage', d: '<path d="' + WR + '"/>' },
    { n: 'Rouage 6 dents', w: B, d: '<path d="' + G6B + '"/><circle cx="8" cy="8" r="1.9"/>' },
    { n: 'Interrupteurs', w: B, d: '<rect x="1.5" y="2" width="13" height="4.5" rx="2.25"/><circle cx="12.25" cy="4.25" r=".9" fill="currentColor"/><rect x="1.5" y="9.5" width="13" height="4.5" rx="2.25"/><circle cx="3.75" cy="11.75" r=".9"/>' },
    { n: 'Rouage épais', w: B, d: '<path d="' + G8B + '"/><circle cx="8" cy="8" r="1.9"/>' },
    { n: 'Soleil à rayons', w: B, d: '<circle cx="8" cy="8" r="2.5"/><path d="M8 2.2V4M8 12v1.8M2.2 8H4M12 8h1.8M3.9 3.9l1.2 1.2M10.9 10.9l1.2 1.2M3.9 12.1l1.2-1.2M10.9 5.1l1.2-1.2"/>' },
    { n: 'Curseurs pleins', d: '<path d="M2 4.5h12M2 11.5h12"/><g ' + S + '><circle cx="5.5" cy="4.5" r="2.3"/><circle cx="10.5" cy="11.5" r="2.3"/></g>' },
    { n: 'Clé pleine', d: '<path d="' + WR + '" ' + S + '/>' },
    { n: 'Rouage plein', d: '<path fill-rule="evenodd" ' + S + ' d="' + G6 + HOLE(2.1) + '"/>' },
    { n: 'Interrupteurs pleins', d: '<path fill-rule="evenodd" ' + S + ' d="M4 2h8a2.5 2.5 0 0 1 0 5H4a2.5 2.5 0 0 1 0-5zm8 1.2a1.3 1.3 0 1 0 0 2.6a1.3 1.3 0 1 0 0-2.6z"/><rect x="2.2" y="9.7" width="11.6" height="3.6" rx="1.8"/><circle cx="4" cy="11.5" r="1.3" ' + S + '/>' },
    { n: 'Rouage teinté', d: '<path fill-rule="evenodd" ' + T + ' d="' + G8 + HOLE(2.2) + '"/>' },
    { n: 'Rouage fin teinté', d: '<path fill-rule="evenodd" ' + T + ' d="' + G10 + HOLE(2) + '"/>' },
    { n: 'Curseurs teintés', d: '<g ' + TN + '><rect x="1.5" y="3.5" width="13" height="2" rx="1"/><rect x="1.5" y="10.5" width="13" height="2" rx="1"/></g><path d="M2.2 4.5h1.3M2.2 11.5h6.3"/><circle cx="5.5" cy="4.5" r="2"/><circle cx="10.5" cy="11.5" r="2"/>' },
    { n: 'Clé teintée', d: '<path d="' + WR + '" ' + T + '/>' },
    { n: 'Écrou hexagonal', ...SH, d: '<path d="M5 2.8h6l3 5.2-3 5.2H5L2 8z"/><circle cx="8" cy="8" r="2"/>' },
    { n: 'Bascules carrées', ...SH, d: '<rect x="1.5" y="2.5" width="13" height="4"/><rect x="9.5" y="2.5" width="5" height="4" fill="currentColor"/><rect x="1.5" y="9.5" width="13" height="4"/><path d="M6.5 9.5v4"/>' },
    { n: 'Rouage à dents carrées', ...SH, d: '<path d="' + G8S + '"/><circle cx="8" cy="8" r="2.2"/>' },
    { n: 'Rayons tranchés', w: 1.5, j: 'miter', cap: 'butt', d: '<circle cx="8" cy="8" r="2.6"/><path d="M8 1.5V4M8 12v2.5M1.5 8H4M12 8h2.5M3.4 3.4l1.8 1.8M10.8 10.8l1.8 1.8M3.4 12.6l1.8-1.8M10.8 5.2l1.8-1.8"/>' },
    { n: 'Curseurs verticaux', w: G, d: '<path d="M4 2v2.5M4 7.5V14M8 2v6.5M8 11.5V14M12 2v1.5M12 6.5V14"/><circle cx="4" cy="6" r="1.5"/><circle cx="8" cy="10" r="1.5"/><circle cx="12" cy="5" r="1.5"/>' },
    { n: 'Clé géométrique', w: G, d: '<path d="M9.94 2.35L10.5 5.5l3.15.56A3.2 3.2 0 1 1 9.94 2.35z"/><path d="M8.24 7.76L2.5 13.5"/>' },
    { n: 'Écrou géométrique', w: G, d: '<path d="M8 1.8l5.4 3.1v6.2L8 14.2l-5.4-3.1V4.9z"/><circle cx="8" cy="8" r="2.3"/>' },
    { n: 'Bascules fines', w: G, d: '<rect x="1.5" y="2.5" width="13" height="4.5" rx="2.25"/><circle cx="12.25" cy="4.75" r="1.25"/><rect x="1.5" y="9" width="13" height="4.5" rx="2.25"/><circle cx="3.75" cy="11.25" r="1.25"/>' },
  ])

  ICONS.add('home', [
    { n: 'Maison simple', d: '<path d="' + HA + '"/>' },
    { n: 'Maison à porte', d: '<path d="' + HA + '"/><path d="' + DOOR + '"/>' },
    { n: 'Toit et cheminée', d: '<path d="M2 7.3l6-5.1 6 5.1"/><path d="M3.7 5.9V14h8.6V5.9M10.6 4.4V2.6h1.6v3.1M6.8 14v-3.3h2.4V14"/>' },
    { n: 'Fenêtre d’appli', d: '<rect x="1.5" y="2.5" width="13" height="11" rx="1.2"/><path d="M1.5 5.5h13M3.6 4h.01M5.2 4h.01"/>' },
    { n: 'Info cerclée', w: B, d: '<circle cx="8" cy="8" r="6"/><path d="M8 7.3V11M8 4.8h.01"/>' },
    { n: 'Maison Fluent', w: B, d: '<path d="' + HF + '"/>' },
    { n: 'Maison épaisse', w: B, d: '<path d="' + HA + '"/>' },
    { n: 'Maison à porte épaisse', w: B, d: '<path d="' + HA + '"/><path d="M6.3 14v-3.3h3.4V14"/>' },
    { n: 'Toit et murs pleins', d: '<g ' + S + '><path d="M8 1.5L1.4 7.1l1 1.15L8 3.5l5.6 4.75 1-1.15z"/><path d="M3.6 8.6L8 4.9l4.4 3.7v5.9h-3v-3.4H6.6v3.4h-3z"/></g>' },
    { n: 'Fenêtre pleine', d: '<path fill-rule="evenodd" ' + S + ' d="M2.7 2.5h10.6a1.2 1.2 0 0 1 1.2 1.2v8.6a1.2 1.2 0 0 1-1.2 1.2H2.7a1.2 1.2 0 0 1-1.2-1.2V3.7a1.2 1.2 0 0 1 1.2-1.2zM3 6v6h10V6z"/>' },
    { n: 'Info pleine', d: '<path fill-rule="evenodd" ' + S + ' d="M8 1.5a6.5 6.5 0 1 0 0 13a6.5 6.5 0 1 0 0-13zM7.25 7h1.5v4.8h-1.5zM8 4a.95.95 0 1 0 0 1.9a.95.95 0 1 0 0-1.9z"/>' },
    { n: 'Maison Fluent pleine', d: '<path ' + S + ' d="' + HF + '"/>' },
    { n: 'Maison teintée', d: '<path d="' + HA + '" ' + T + '/>' },
    { n: 'Maison teintée à porte', d: '<path d="' + HA + '" ' + T + '/><path d="' + DOOR + '"/>' },
    { n: 'Toit et murs teintés', d: '<path d="M3.7 5.9L8 2.2l4.3 3.7V14H3.7z" ' + TN + '/><path d="M2 7.3l6-5.1 6 5.1"/><path d="M3.7 5.9V14h8.6V5.9M10.6 4.4V2.6h1.6v3.1M6.8 14v-3.3h2.4V14"/>' },
    { n: 'Fenêtre teintée', d: '<path d="M1.5 5.5h13v6.8a1.2 1.2 0 0 1-1.2 1.2H2.7a1.2 1.2 0 0 1-1.2-1.2z" ' + TN + '/><rect x="1.5" y="2.5" width="13" height="11" rx="1.2"/><path d="M1.5 5.5h13M3.6 4h.01M5.2 4h.01"/>' },
    { n: 'Info carrée', ...SH, d: '<rect x="2" y="2" width="12" height="12"/><path d="M8 7v4.5M8 4.75h.01"/>' },
    { n: 'Maison à créneau', ...SH, d: '<path d="M2 6.5L8 2l6 4.5V14h-4v-4H6v4H2z"/>' },
    { n: 'Maison pointue', ...SH, d: '<path d="M2.5 6.5L8 2l5.5 4.5V14h-11z"/>' },
    { n: 'Maison vive à porte', ...SH, d: '<path d="M2 7l6-5 6 5v7H2z"/><path d="M6.5 14v-4h3v4"/>' },
    { n: 'Maison géométrique', w: G, d: '<path d="M2 7l6-5 6 5"/><rect x="3.5" y="7" width="9" height="7"/><circle cx="8" cy="10.5" r="1.5"/>' },
    { n: 'Panneau à volet', w: G, d: '<rect x="1.5" y="2.5" width="13" height="11" rx="1"/><path d="M1.5 5.5h13M5.5 5.5v8"/>' },
    { n: 'Info fine', w: G, d: '<circle cx="8" cy="8" r="6.3"/><path d="M8 7v4.5"/><circle cx="8" cy="4.8" r=".75" ' + S + '/>' },
    { n: 'Maison à arche', w: G, d: '<path d="M2 7.5l6-5 6 5"/><path d="M3.5 6.5V14h9V6.5M6.5 14v-3a1.5 1.5 0 0 1 3 0v3"/>' },
  ])

  ICONS.add('kbd', [
    { n: 'Clavier classique', d: '<rect x="1.5" y="4" width="13" height="8" rx="1.2"/><path d="M4 6.5h.01M6.7 6.5h.01M9.3 6.5h.01M12 6.5h.01M5 9.5h6"/>' },
    { n: 'Touche unique', d: '<rect x="2" y="2" width="12" height="12" rx="2.5"/><rect x="4.5" y="4" width="7" height="6.5" rx="1"/>' },
    { n: 'Combinaison de touches', d: '<rect x="1.5" y="5.5" width="5" height="5" rx="1"/><rect x="9.5" y="5.5" width="5" height="5" rx="1"/><path d="M8 7.2v1.6M7.2 8h1.6"/>' },
    { n: 'Touches séparées', d: '<rect x="1.5" y="3" width="3" height="3.5" rx=".7"/><rect x="6.5" y="3" width="3" height="3.5" rx=".7"/><rect x="11.5" y="3" width="3" height="3.5" rx=".7"/><rect x="1.5" y="9.5" width="13" height="3.5" rx=".7"/>' },
    { n: 'Touche éclair', w: B, d: '<rect x="2" y="2" width="12" height="12" rx="2.5"/><path d="M8.8 4.5L6.3 8.3h3.4L7.2 11.5"/>' },
    { n: 'Touches fléchées', w: B, d: '<path d="M6.2 3h3.6v4.5H14V13H2V7.5h4.2z"/><path d="M6.2 7.5V13M9.8 7.5V13"/>' },
    { n: 'Clavier épais', w: B, d: '<rect x="1.5" y="3.5" width="13" height="9" rx="1.5"/><path d="M4.3 6.5h.01M8 6.5h.01M11.7 6.5h.01M5.5 9.5h5"/>' },
    { n: 'Touche épaisse', w: B, d: '<rect x="2" y="2" width="12" height="12" rx="2.5"/><rect x="4.8" y="4.5" width="6.4" height="5.6" rx="1"/>' },
    { n: 'Combinaison pleine', d: '<g ' + S + '><rect x="1.5" y="5" width="5" height="6" rx="1"/><rect x="9.5" y="5" width="5" height="6" rx="1"/></g><path d="M8 7.2v1.6M7.2 8h1.6"/>' },
    { n: 'Touches pleines', d: '<g ' + S + '><rect x="1.5" y="3" width="3.4" height="3.5" rx=".7"/><rect x="6.3" y="3" width="3.4" height="3.5" rx=".7"/><rect x="11.1" y="3" width="3.4" height="3.5" rx=".7"/><rect x="1.5" y="8.5" width="13" height="4.5" rx=".7"/></g>' },
    { n: 'Touche éclair pleine', d: '<path fill-rule="evenodd" ' + S + ' d="M4.5 1.5h7a3 3 0 0 1 3 3v7a3 3 0 0 1-3 3h-7a3 3 0 0 1-3-3v-7a3 3 0 0 1 3-3zM9.2 3.8L5.4 8.9h2.5l-1.1 3.3 3.8-5.1H8.1z"/>' },
    { n: 'Flèches pleines', d: '<g ' + S + '><rect x="6.2" y="2.5" width="3.6" height="4" rx=".6"/><rect x="1.5" y="7.5" width="4.2" height="5" rx=".6"/><rect x="6.2" y="7.5" width="3.6" height="5" rx=".6"/><rect x="10.3" y="7.5" width="4.2" height="5" rx=".6"/></g>' },
    { n: 'Clavier teinté', d: '<rect x="1.5" y="4" width="13" height="8" rx="1.2" ' + T + '/><path d="M4 6.5h.01M6.7 6.5h.01M9.3 6.5h.01M12 6.5h.01M5 9.5h6"/>' },
    { n: 'Touche teintée', d: '<rect x="2" y="2" width="12" height="12" rx="2.5"/><rect x="4.5" y="4" width="7" height="6.5" rx="1" ' + T + '/>' },
    { n: 'Combinaison teintée', d: '<rect x="1.5" y="5.5" width="5" height="5" rx="1" ' + T + '/><rect x="9.5" y="5.5" width="5" height="5" rx="1" ' + T + '/><path d="M8 7.2v1.6M7.2 8h1.6"/>' },
    { n: 'Barre d’espace teintée', d: '<rect x="1.5" y="3" width="3" height="3.5" rx=".7"/><rect x="6.5" y="3" width="3" height="3.5" rx=".7"/><rect x="11.5" y="3" width="3" height="3.5" rx=".7"/><rect x="1.5" y="9.5" width="13" height="3.5" rx=".7" ' + T + '/>' },
    { n: 'Touche éclair vive', ...SH, d: '<rect x="2" y="2" width="12" height="12"/><path d="M9 4L5.5 8.6h3L7 12"/>' },
    { n: 'Flèches à angles vifs', ...SH, d: '<path d="M6.25 2.5h3.5V7H14v6.5H2V7h4.25z"/><path d="M6.25 7v6.5M9.75 7v6.5M7.25 5.25l.75-.75.75.75"/>' },
    { n: 'Clavier vif', ...SH, d: '<rect x="1.5" y="4" width="13" height="8"/><path d="M4 6.5h.01M6.65 6.5h.01M9.35 6.5h.01M12 6.5h.01M5.5 9.5h5"/>' },
    { n: 'Touche biseautée', ...SH, d: '<rect x="2" y="2" width="12" height="12"/><rect x="4.5" y="4" width="7" height="6.5"/><path d="M2 2l2.5 2M14 2l-2.5 2M2 14l2.5-3.5M14 14l-2.5-3.5"/>' },
    { n: 'Touches rondes', w: G, d: '<circle cx="4.2" cy="8" r="2.7"/><circle cx="11.8" cy="8" r="2.7"/><path d="M8 7.2v1.6M7.2 8h1.6"/>' },
    { n: 'Clavier en touches fines', w: G, d: '<rect x="1.5" y="3" width="3" height="2.2" rx=".5"/><rect x="6.5" y="3" width="3" height="2.2" rx=".5"/><rect x="11.5" y="3" width="3" height="2.2" rx=".5"/><rect x="1.5" y="6.9" width="3" height="2.2" rx=".5"/><rect x="6.5" y="6.9" width="3" height="2.2" rx=".5"/><rect x="11.5" y="6.9" width="3" height="2.2" rx=".5"/><rect x="4" y="10.8" width="8" height="2.2" rx=".5"/>' },
    { n: 'Touche ronde éclair', w: G, d: '<circle cx="8" cy="8" r="6.3"/><path d="M8.8 4.5L6.3 8.3h3.4L7.2 11.5"/>' },
    { n: 'Flèches fines', w: G, d: '<rect x="6.4" y="3.5" width="3.2" height="3.2" rx=".6"/><rect x="1.5" y="8.6" width="3.2" height="3.2" rx=".6"/><rect x="6.4" y="8.6" width="3.2" height="3.2" rx=".6"/><rect x="11.3" y="8.6" width="3.2" height="3.2" rx=".6"/><path d="M7.2 5.5l.8-.8.8.8"/>' },
  ])

  ICONS.add('vid', [
    { n: 'Caméscope', d: '<rect x="1.5" y="4" width="9.5" height="8" rx="1.5"/><path d="M11 6.8l2.9-1.7a.4.4 0 0 1 .6.35v5.1a.4.4 0 0 1-.6.35L11 9.2"/>' },
    { n: 'Point d’enregistrement', d: '<circle cx="8" cy="8" r="6.3"/><circle cx="8" cy="8" r="2.8" ' + S + '/>' },
    { n: 'Clap de cinéma', d: '<path d="M1.5 6h13v6.5a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1z"/><path d="M2.5 2.5h11a1 1 0 0 1 1 1V6h-13V3.5a1 1 0 0 1 1-1z"/><path d="M6 2.5L4.5 6M10.5 2.5L9 6"/>' },
    { n: 'Écran + REC', d: '<rect x="1.5" y="2.5" width="13" height="9" rx="1.2"/><path d="M5.5 14h5M8 11.5V14"/><circle cx="8" cy="7" r="1.8" ' + S + '/>' },
    { n: 'Viseur REC', w: B, d: '<path d="M2 5.5V3a1 1 0 0 1 1-1h2.5M10.5 2H13a1 1 0 0 1 1 1v2.5M14 10.5V13a1 1 0 0 1-1 1h-2.5M5.5 14H3a1 1 0 0 1-1-1v-2.5"/><circle cx="8" cy="8" r="2" ' + S + '/>' },
    { n: 'Caméra à bobines', w: B, d: '<circle cx="3.8" cy="3.9" r="1.7"/><circle cx="9.2" cy="3.9" r="1.7"/><rect x="2" y="7.5" width="9" height="6" rx="1"/><path d="M11 9.6l3-1.6v5l-3-1.6"/>' },
    { n: 'Caméscope épais', w: B, d: '<rect x="2" y="4" width="9" height="8" rx="1.5"/><path d="M11 6.9l2.4-1.5a.4.4 0 0 1 .6.35v4.5a.4.4 0 0 1-.6.35L11 9.1"/>' },
    { n: 'Cible REC', w: B, d: '<circle cx="8" cy="8" r="5.9"/><circle cx="8" cy="8" r="2.6" ' + S + '/>' },
    { n: 'Clap plein', d: '<g ' + S + '><path d="M1.5 7h13v5.5a1.5 1.5 0 0 1-1.5 1.5H3a1.5 1.5 0 0 1-1.5-1.5z"/><path d="M1.5 3.5A1.5 1.5 0 0 1 3 2h2.2L3.6 5.8H1.5zM6.7 2h3L8.1 5.8h-3zM11.2 2H13a1.5 1.5 0 0 1 1.5 1.5v2.3H9.6z"/></g>' },
    { n: 'Écran plein ajouré', d: '<path fill-rule="evenodd" ' + S + ' d="M2.7 2.5h10.6a1.2 1.2 0 0 1 1.2 1.2v6.6a1.2 1.2 0 0 1-1.2 1.2H2.7a1.2 1.2 0 0 1-1.2-1.2V3.7a1.2 1.2 0 0 1 1.2-1.2zM8 5.2a1.8 1.8 0 1 0 0 3.6a1.8 1.8 0 1 0 0-3.6z"/><path d="M5.5 14h5M8 11.5V14"/>' },
    { n: 'Viseur plein', d: '<g ' + S + '><path d="M1.5 1.5h4v1.6H3.1v2.4H1.5z"/><path d="M14.5 1.5h-4v1.6h2.4v2.4h1.6z"/><path d="M1.5 14.5h4v-1.6H3.1v-2.4H1.5z"/><path d="M14.5 14.5h-4v-1.6h2.4v-2.4h1.6z"/><circle cx="8" cy="8" r="2.6"/></g>' },
    { n: 'Caméra pleine', d: '<g ' + S + '><circle cx="4" cy="3.9" r="1.9"/><circle cx="9.2" cy="3.9" r="1.9"/><rect x="2" y="7" width="9" height="6.5" rx="1"/><path d="M11.8 9.2l2.7-1.5v5.6l-2.7-1.5z"/></g>' },
    { n: 'Caméscope teinté', d: '<rect x="1.5" y="4" width="9.5" height="8" rx="1.5" ' + T + '/><path d="M11 6.8l2.9-1.7a.4.4 0 0 1 .6.35v5.1a.4.4 0 0 1-.6.35L11 9.2"/>' },
    { n: 'REC teinté', d: '<circle cx="8" cy="8" r="6.3" ' + T + '/><circle cx="8" cy="8" r="2.8" ' + S + '/>' },
    { n: 'Clap teinté', d: '<path d="M1.5 6h13v6.5a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1z" ' + T + '/><path d="M2.5 2.5h11a1 1 0 0 1 1 1V6h-13V3.5a1 1 0 0 1 1-1z"/><path d="M6 2.5L4.5 6M10.5 2.5L9 6"/>' },
    { n: 'Écran teinté', d: '<rect x="1.5" y="2.5" width="13" height="9" rx="1.2" ' + T + '/><path d="M5.5 14h5M8 11.5V14"/><circle cx="8" cy="7" r="1.8" ' + S + '/>' },
    { n: 'Viseur vif', ...SH, d: '<path d="M2 5V2h3M11 2h3v3M14 11v3h-3M5 14H2v-3"/><circle cx="8" cy="8" r="2.3" ' + S + '/>' },
    { n: 'Caméra anguleuse', ...SH, d: '<circle cx="3.8" cy="4" r="1.6"/><circle cx="8.6" cy="4" r="1.6"/><rect x="1.5" y="7.3" width="9" height="6.2"/><path d="M10.5 9.4l3.5-1.4v5l-3.5-1.4"/>' },
    { n: 'Caméscope vif', ...SH, d: '<rect x="1.5" y="4" width="9" height="8"/><path d="M10.5 6.5L13.5 5v6l-3-1.5"/>' },
    { n: 'REC carré', ...SH, d: '<rect x="2" y="2" width="12" height="12"/><circle cx="8" cy="8" r="3" ' + S + '/>' },
    { n: 'Clap ouvert', w: G, d: '<rect x="2" y="6.5" width="12" height="7"/><path d="M2 6.5V5l11.5-3.2.4 1.5z"/><path d="M5.5 4.1l.9 1.4M9.3 3l.9 1.4"/>' },
    { n: 'Écran de capture', w: G, d: '<rect x="1.5" y="2.5" width="13" height="9"/><path d="M5 14h6M8 11.5V14"/><circle cx="8" cy="7" r="2"/>' },
    { n: 'Viseur à cible', w: G, d: '<path d="M2 5V3a1 1 0 0 1 1-1h2M11 2h2a1 1 0 0 1 1 1v2M14 11v2a1 1 0 0 1-1 1h-2M5 14H3a1 1 0 0 1-1-1v-2"/><circle cx="8" cy="8" r="3"/><circle cx="8" cy="8" r="1.2" ' + S + '/>' },
    { n: 'Caméra géométrique', w: G, d: '<circle cx="4" cy="4.2" r="1.8"/><circle cx="9" cy="4.2" r="1.8"/><rect x="1.5" y="7.5" width="9.5" height="6"/><path d="M11 10.5l3.5-2.5v5z"/>' },
  ])
})()
