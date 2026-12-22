// The icons redrawn in the Windows 11 style (Fluent System Icons, 20 px
// size; review sheet: docs/design/icons/fluent.html). Same names and
// metaphors as the duotone pack of Icon.svelte, on a 20 × 20 grid.
//
// Each icon has two forms, as Fluent does:
// - `r` (Regular): inner SVG markup for a root
//   `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor"
//   stroke-width="1" stroke-linecap="round" stroke-linejoin="round">`.
//   Even 1 px outlines; the few small solid dots carry
//   `fill="currentColor" stroke="none"`.
// - `f` (Filled, for the selected / pressed state): drawn through a mask.
//   The renderer builds
//   `<mask><g fill="#fff" stroke="#fff">{solid}</g><g fill="#000" stroke="#000">{cut}</g></mask>`
//   and paints a 20 × 20 rect of currentColor through it. In `solid`,
//   closed shapes become solid and stroked lines solid lines (`fill="none"`
//   keeps a shape a line only); `cut` knocks details out of it. Both
//   inherit the root's stroke width (1) unless they set their own.
// - `c` (Colour, as the Windows 11 Settings navigation icons): solid
//   shapes, no outlines, root `stroke="none"`. Classes only: `p` main shape
//   (gradient of `hue`, light top-left → dark bottom-right), `s` secondary
//   shape (gradient of `hue2`, else `hue`), `d` deep detail (darkest shade
//   of `hue`), `l` light detail (near-white). A `d`/`l` element with
//   `fill="none"` is a line, stroked in that colour. Paint order = markup.
export type Hue = 'blue' | 'sky' | 'teal' | 'green' | 'yellow' | 'orange' | 'red' | 'pink' | 'purple' | 'grey'
export type FluentIcon = { r: string; f: { solid: string; cut?: string }; c: { hue: Hue; hue2?: Hue; m: string } }

const N = 'fill="none"'

export const FLUENT = {
  // Archive box: a lid over a box with a handle slot.
  lib: {
    r: '<rect x="2.5" y="3.5" width="15" height="4" rx="1.5"/><path d="M3.5 7.5v7a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2v-7M8 10.5h4"/>',
    f: {
      solid: '<rect x="2.5" y="3.5" width="15" height="4" rx="1.5"/><path d="M3.5 7.5h13v7a2 2 0 0 1-2 2h-9a2 2 0 0 1-2-2z"/>',
      cut: '<path d="M2 8.25h16"/><path stroke-width="1.5" d="M8 11h4"/>',
    },
    c: { hue: 'yellow', hue2: 'orange', m: '<path class="p" d="M3 7.5h14v7a2.5 2.5 0 0 1-2.5 2.5h-9A2.5 2.5 0 0 1 3 14.5z"/><rect class="s" x="2" y="3" width="16" height="5" rx="2"/><path class="d" fill="none" stroke-width="1.5" d="M8 11h4"/>' },
  },
  // Four squares.
  all: {
    r: '<rect x="2.5" y="2.5" width="6" height="6" rx="1.5"/><rect x="11.5" y="2.5" width="6" height="6" rx="1.5"/><rect x="2.5" y="11.5" width="6" height="6" rx="1.5"/><rect x="11.5" y="11.5" width="6" height="6" rx="1.5"/>',
    f: {
      solid: '<rect x="2.5" y="2.5" width="6" height="6" rx="1.5"/><rect x="11.5" y="2.5" width="6" height="6" rx="1.5"/><rect x="2.5" y="11.5" width="6" height="6" rx="1.5"/><rect x="11.5" y="11.5" width="6" height="6" rx="1.5"/>',
    },
    c: { hue: 'blue', hue2: 'sky', m: '<rect class="p" x="2" y="2" width="7" height="7" rx="2"/><rect class="s" x="11" y="2" width="7" height="7" rx="2"/><rect class="s" x="2" y="11" width="7" height="7" rx="2"/><rect class="p" x="11" y="11" width="7" height="7" rx="2"/>' },
  },
  // Five-pointed star (favourites).
  star: {
    r: '<path d="M10 2.7L12.2 7.57L17.51 8.16L13.57 11.76L14.64 16.99L10 14.35L5.36 16.99L6.43 11.76L2.49 8.16L7.8 7.57z"/>',
    f: { solid: '<path d="M10 2.7L12.2 7.57L17.51 8.16L13.57 11.76L14.64 16.99L10 14.35L5.36 16.99L6.43 11.76L2.49 8.16L7.8 7.57z"/>' },
    c: { hue: 'yellow', hue2: 'orange', m: '<path class="p" d="M10 2.7L12.2 7.57L17.51 8.16L13.57 11.76L14.64 16.99L10 14.35L5.36 16.99L6.43 11.76L2.49 8.16L7.8 7.57z"/>' },
  },
  // Scissors over a dashed cut line.
  scissors: {
    r: '<circle cx="5" cy="4.75" r="2"/><circle cx="5" cy="10.75" r="2"/><path d="M6.8 5.7 17 11.2M6.8 9.8 17 4.3M2.5 16h2.5M8.75 16h2.5M14.5 16h3"/>',
    f: {
      solid: `<circle cx="5" cy="4.75" r="2"/><circle cx="5" cy="10.75" r="2"/><path ${N} stroke-width="1.5" d="M6.8 5.7 17 11.2M6.8 9.8 17 4.3M2.5 16h2.5M8.75 16h2.5M14.5 16h3"/>`,
      cut: '<circle cx="5" cy="4.75" r=".9" stroke="none"/><circle cx="5" cy="10.75" r=".9" stroke="none"/>',
    },
    c: { hue: 'pink', hue2: 'grey', m: '<path class="s" d="M6.37 6.49 7.23 4.91 17 11.2zM7.23 10.59 6.37 9.01 17 4.3z"/><circle class="p" cx="5" cy="4.75" r="2.5"/><circle class="p" cx="5" cy="10.75" r="2.5"/><circle class="l" cx="5" cy="4.75" r="1"/><circle class="l" cx="5" cy="10.75" r="1"/><rect class="s" x="2" y="15.3" width="3.5" height="1.4" rx=".7"/><rect class="s" x="8.25" y="15.3" width="3.5" height="1.4" rx=".7"/><rect class="s" x="14" y="15.3" width="4" height="1.4" rx=".7"/>' },
  },
  // Handheld console.
  game: {
    r: '<rect x="5" y="2.5" width="10" height="15" rx="2"/><rect x="7" y="4.5" width="6" height="5" rx="1"/><path d="M8.25 11.75v2.5M7 13h2.5"/><circle cx="12.25" cy="13" r="1" fill="currentColor" stroke="none"/>',
    f: {
      solid: '<rect x="5" y="2.5" width="10" height="15" rx="2"/>',
      cut: '<rect x="7" y="4.5" width="6" height="5" rx="1" stroke="none"/><path stroke-width="1.25" d="M8.25 11.75v2.5M7 13h2.5"/><circle cx="12.25" cy="13" r="1.1" stroke="none"/>',
    },
    c: { hue: 'purple', hue2: 'sky', m: '<rect class="p" x="4.5" y="2" width="11" height="16" rx="2.5"/><rect class="s" x="6.75" y="4.25" width="6.5" height="5.5" rx="1"/><path class="l" fill="none" stroke-width="1.5" d="M8.25 11.75v2.5M7 13h2.5"/><circle class="l" cx="12.25" cy="13" r="1.1"/>' },
  },
  // Three sliders.
  gear: {
    r: '<path d="M5 2.5v3.5M5 10v7.5M10 2.5v8M10 14.5v3M15 2.5v1M15 7.5v10"/><circle cx="5" cy="8" r="2"/><circle cx="10" cy="12.5" r="2"/><circle cx="15" cy="5.5" r="2"/>',
    f: {
      solid: `<path ${N} stroke-width="1.5" d="M5 2.5v15M10 2.5v15M15 2.5v15"/><circle cx="5" cy="8" r="2.25"/><circle cx="10" cy="12.5" r="2.25"/><circle cx="15" cy="5.5" r="2.25"/>`,
    },
    c: { hue: 'grey', hue2: 'sky', m: '<rect class="p" x="4.25" y="2.5" width="1.5" height="15" rx=".75"/><rect class="p" x="9.25" y="2.5" width="1.5" height="15" rx=".75"/><rect class="p" x="14.25" y="2.5" width="1.5" height="15" rx=".75"/><circle class="s" cx="5" cy="8" r="2.5"/><circle class="s" cx="10" cy="12.5" r="2.5"/><circle class="s" cx="15" cy="5.5" r="2.5"/><circle class="l" cx="5" cy="8" r=".9"/><circle class="l" cx="10" cy="12.5" r=".9"/><circle class="l" cx="15" cy="5.5" r=".9"/>' },
  },
  // A window with a title bar (« Général »).
  home: {
    r: '<rect x="2.5" y="3.5" width="15" height="13" rx="2.5"/><path d="M2.5 7.5h15"/><circle cx="5.25" cy="5.5" r=".65" fill="currentColor" stroke="none"/><circle cx="7.25" cy="5.5" r=".65" fill="currentColor" stroke="none"/>',
    f: {
      solid: '<rect x="2.5" y="3.5" width="15" height="13" rx="2.5"/>',
      cut: '<path d="M2 7.5h16"/><circle cx="5.25" cy="5.5" r=".75" stroke="none"/><circle cx="7.25" cy="5.5" r=".75" stroke="none"/>',
    },
    c: { hue: 'sky', hue2: 'blue', m: '<rect class="p" x="2" y="3" width="16" height="14" rx="2.5"/><path class="s" d="M2 5.5A2.5 2.5 0 0 1 4.5 3h11A2.5 2.5 0 0 1 18 5.5v2.25H2z"/><circle class="l" cx="5.25" cy="5.4" r=".75"/><circle class="l" cx="7.5" cy="5.4" r=".75"/>' },
  },
  // Keys: one above, three below.
  kbd: {
    r: '<rect x="8" y="4.5" width="4" height="4" rx="1"/><rect x="2.5" y="11.5" width="4" height="4" rx="1"/><rect x="8" y="11.5" width="4" height="4" rx="1"/><rect x="13.5" y="11.5" width="4" height="4" rx="1"/>',
    f: {
      solid: '<rect x="8" y="4.5" width="4" height="4" rx="1"/><rect x="2.5" y="11.5" width="4" height="4" rx="1"/><rect x="8" y="11.5" width="4" height="4" rx="1"/><rect x="13.5" y="11.5" width="4" height="4" rx="1"/>',
    },
    c: { hue: 'grey', hue2: 'orange', m: '<rect class="s" x="7.5" y="4" width="5" height="5" rx="1.25"/><rect class="p" x="2" y="11" width="5" height="5" rx="1.25"/><rect class="p" x="7.5" y="11" width="5" height="5" rx="1.25"/><rect class="p" x="13" y="11" width="5" height="5" rx="1.25"/>' },
  },
  // Video camera.
  vid: {
    r: '<rect x="2.5" y="5" width="11" height="10" rx="2"/><path d="M13.5 8.5l3.2-1.9a.5.5 0 0 1 .8.43v5.94a.5.5 0 0 1-.8.43l-3.2-1.9"/>',
    f: {
      solid: '<rect x="2.5" y="5" width="11" height="10" rx="2"/><path d="M15 8.6l1.75-1.05a.5.5 0 0 1 .75.43v3.84a.5.5 0 0 1-.75.43L15 11.2z"/>',
    },
    c: { hue: 'red', hue2: 'pink', m: '<rect class="p" x="2" y="4.5" width="12" height="11" rx="2.5"/><path class="s" d="M15 8.5l1.9-1.25A.75.75 0 0 1 18 7.9v4.2a.75.75 0 0 1-1.1.65L15 11.5z"/><circle class="l" cx="5" cy="7.5" r=".9"/>' },
  },
  // A video frame with a play triangle, over a timeline.
  clip: {
    r: '<rect x="2.5" y="2.5" width="15" height="10.5" rx="2"/><path d="M8.5 5.9v3.7a.5.5 0 0 0 .76.43l3-1.85a.5.5 0 0 0 0-.86l-3-1.85a.5.5 0 0 0-.76.43z"/><path d="M2.5 16.5h5M10.5 16.5h7"/><circle cx="9" cy="16.5" r="1.5"/>',
    f: {
      solid: `<rect x="2.5" y="2.5" width="15" height="10.5" rx="2"/><path ${N} stroke-width="1.5" d="M2.5 16.5h15"/><circle cx="9" cy="16.5" r="1.75"/>`,
      cut: '<path d="M8.5 5.9v3.7a.5.5 0 0 0 .76.43l3-1.85a.5.5 0 0 0 0-.86l-3-1.85a.5.5 0 0 0-.76.43z"/>',
    },
    c: { hue: 'teal', hue2: 'grey', m: '<rect class="p" x="2" y="2" width="16" height="11.5" rx="2.5"/><path class="l" d="M8.5 5.6v4.3a.6.6 0 0 0 .9.5l3.4-2.15a.6.6 0 0 0 0-1l-3.4-2.15a.6.6 0 0 0-.9.5z"/><rect class="s" x="2" y="15.75" width="16" height="1.5" rx=".75"/><rect class="p" x="2" y="15.75" width="7" height="1.5" rx=".75"/><circle class="p" cx="9" cy="16.5" r="1.75"/><circle class="l" cx="9" cy="16.5" r=".7"/>' },
  },
  // Camera.
  cam: {
    r: '<path d="M2.5 7.5a2 2 0 0 1 2-2h2l1.3-2h4.4l1.3 2h2a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-11a2 2 0 0 1-2-2z"/><circle cx="10" cy="10.75" r="3"/>',
    f: {
      solid: '<path d="M2.5 7.5a2 2 0 0 1 2-2h2l1.3-2h4.4l1.3 2h2a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-11a2 2 0 0 1-2-2z"/>',
      cut: `<circle ${N} stroke-width="1.25" cx="10" cy="10.75" r="3"/>`,
    },
    c: { hue: 'grey', hue2: 'blue', m: '<path class="p" d="M2 7.5A2.5 2.5 0 0 1 4.5 5h1.7l1.2-1.8a1 1 0 0 1 .8-.4h3.6a1 1 0 0 1 .8.4L13.8 5h1.7A2.5 2.5 0 0 1 18 7.5v7a2.5 2.5 0 0 1-2.5 2.5h-11A2.5 2.5 0 0 1 2 14.5z"/><circle class="l" cx="10" cy="10.5" r="3.75"/><circle class="s" cx="10" cy="10.5" r="2.75"/><circle class="l" cx="9.1" cy="9.6" r=".7"/>' },
  },
  // Folder.
  folder: {
    r: '<path d="M2.5 5.5a2 2 0 0 1 2-2h2.9a2 2 0 0 1 1.4.6l1.4 1.4h5.3a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-11a2 2 0 0 1-2-2z"/><path d="M2.5 8h5a1 1 0 0 0 .7-.3l2-2"/>',
    f: {
      solid: '<path d="M2.5 5.5a2 2 0 0 1 2-2h2.9a2 2 0 0 1 1.4.6l1.4 1.4h5.3a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-11a2 2 0 0 1-2-2z"/>',
      cut: `<path ${N} d="M2 8h5.5a1 1 0 0 0 .7-.3l2-2"/>`,
    },
    c: { hue: 'yellow', hue2: 'orange', m: '<path class="s" d="M2 5a2 2 0 0 1 2-2h3.4a2 2 0 0 1 1.4.6L10.2 5H16a2 2 0 0 1 2 2v2H2z"/><path class="p" d="M2 8.5a1 1 0 0 1 1-1h4.5l2-2h7A1.5 1.5 0 0 1 18 7v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z"/>' },
  },
  // Large tiles (view mode).
  tiles: {
    r: '<rect x="2.5" y="2.5" width="6.5" height="6.5" rx="2"/><rect x="11" y="2.5" width="6.5" height="6.5" rx="2"/><rect x="2.5" y="11" width="6.5" height="6.5" rx="2"/><rect x="11" y="11" width="6.5" height="6.5" rx="2"/>',
    f: {
      solid: '<rect x="2.5" y="2.5" width="6.5" height="6.5" rx="2"/><rect x="11" y="2.5" width="6.5" height="6.5" rx="2"/><rect x="2.5" y="11" width="6.5" height="6.5" rx="2"/><rect x="11" y="11" width="6.5" height="6.5" rx="2"/>',
    },
    c: { hue: 'sky', hue2: 'blue', m: '<rect class="p" x="2" y="2" width="7.5" height="7.5" rx="2.25"/><rect class="p" x="10.5" y="2" width="7.5" height="7.5" rx="2.25"/><rect class="p" x="2" y="10.5" width="7.5" height="7.5" rx="2.25"/><rect class="p" x="10.5" y="10.5" width="7.5" height="7.5" rx="2.25"/>' },
  },
  // Picture: sun and a slope.
  image: {
    r: '<rect x="2.5" y="3.5" width="15" height="13" rx="2.5"/><circle cx="7" cy="7.75" r="1.5"/><path d="M17.3 14.3l-3.6-3.25a1 1 0 0 0-1.36.02L5.4 16.3"/>',
    f: {
      solid: '<rect x="2.5" y="3.5" width="15" height="13" rx="2.5"/>',
      cut: `<circle cx="7" cy="7.75" r="1.6" stroke="none"/><path ${N} stroke-width="1.25" d="M17.3 14.3l-3.6-3.25a1 1 0 0 0-1.36.02L5.4 16.3"/>`,
    },
    c: { hue: 'sky', hue2: 'green', m: '<rect class="p" x="2" y="3" width="16" height="14" rx="2.5"/><path class="s" d="M18 14.2l-4.3-3.7a1 1 0 0 0-1.36.03L5.4 17H15.5a2.5 2.5 0 0 0 2.5-2.5z"/><circle class="l" cx="7" cy="7.75" r="1.75"/>' },
  },
  // A list in a frame.
  list: {
    r: '<rect x="2.5" y="2.5" width="15" height="15" rx="2.5"/><circle cx="6.25" cy="6.75" r=".75" fill="currentColor" stroke="none"/><circle cx="6.25" cy="10" r=".75" fill="currentColor" stroke="none"/><circle cx="6.25" cy="13.25" r=".75" fill="currentColor" stroke="none"/><path d="M8.75 6.75h5M8.75 10h5M8.75 13.25h5"/>',
    f: {
      solid: '<rect x="2.5" y="2.5" width="15" height="15" rx="2.5"/>',
      cut: '<circle cx="6.25" cy="6.75" r=".85" stroke="none"/><circle cx="6.25" cy="10" r=".85" stroke="none"/><circle cx="6.25" cy="13.25" r=".85" stroke="none"/><path stroke-width="1.2" d="M8.75 6.75h5M8.75 10h5M8.75 13.25h5"/>',
    },
    c: { hue: 'blue', m: '<rect class="p" x="2" y="2" width="16" height="16" rx="2.5"/><circle class="l" cx="6.25" cy="6.75" r=".9"/><circle class="l" cx="6.25" cy="10" r=".9"/><circle class="l" cx="6.25" cy="13.25" r=".9"/><path class="l" fill="none" stroke-width="1.4" d="M8.75 6.75h5M8.75 10h5M8.75 13.25h5"/>' },
  },
  // A table: header row and first column.
  details: {
    r: '<rect x="2.5" y="3.5" width="15" height="13" rx="2.5"/><path d="M2.5 7.5h15M2.5 12h15M7.5 7.5v9"/>',
    f: {
      solid: '<rect x="2.5" y="3.5" width="15" height="13" rx="2.5"/>',
      cut: '<path d="M2 7.5h16M2 12h16M7.5 7.5v9.5"/>',
    },
    c: { hue: 'grey', hue2: 'blue', m: '<rect class="p" x="2" y="3" width="16" height="14" rx="2.5"/><path class="s" d="M2 5.5A2.5 2.5 0 0 1 4.5 3h11A2.5 2.5 0 0 1 18 5.5v2H2z"/><path class="l" fill="none" d="M2.5 12h15M7.5 8v8.5"/>' },
  },
  // Magnifier.
  search: {
    r: '<circle cx="8.5" cy="8.5" r="5.5"/><path d="M12.5 12.5l5 5"/>',
    f: {
      solid: `<circle ${N} stroke-width="2" cx="8.5" cy="8.5" r="5.25"/><path ${N} stroke-width="2" d="M12.5 12.5l4.75 4.75"/>`,
    },
    c: { hue: 'blue', hue2: 'sky', m: '<rect class="p" x="11.5" y="13.9" width="7" height="2.2" rx="1.1" transform="rotate(45 15 15)"/><circle class="s" cx="8.5" cy="8.5" r="4.6"/><path class="p" fill-rule="evenodd" d="M8.5 2.5a6 6 0 1 1 0 12 6 6 0 0 1 0-12zm0 1.75a4.25 4.25 0 1 0 0 8.5 4.25 4.25 0 0 0 0-8.5z"/><path class="l" fill="none" d="M6 8a2.5 2.5 0 0 1 2-2"/>' },
  },
  // A text field with an I-beam.
  rename: {
    r: '<path d="M9.5 6h-5a2 2 0 0 0-2 2v4a2 2 0 0 0 2 2h5M13.5 6h2a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2h-2M5.5 10h2.5M11.5 3.5v13M10 3.5h3M10 16.5h3"/>',
    f: {
      solid: `<path d="M9.5 6h-5a2 2 0 0 0-2 2v4a2 2 0 0 0 2 2h5zM13.75 6h1.75a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2h-1.75z"/><path ${N} stroke-width="1.25" d="M11.5 3.5v13M10 3.5h3M10 16.5h3"/>`,
      cut: '<path stroke-width="1.25" d="M5.5 10h2.5"/>',
    },
    c: { hue: 'sky', hue2: 'blue', m: '<path class="p" d="M9.5 5.5h-5A2.5 2.5 0 0 0 2 8v4a2.5 2.5 0 0 0 2.5 2.5h5zM13.75 5.5h1.75A2.5 2.5 0 0 1 18 8v4a2.5 2.5 0 0 1-2.5 2.5h-1.75z"/><path class="l" fill="none" stroke-width="1.5" d="M5.25 10h2.75"/><rect class="d" x="10.85" y="2.5" width="1.5" height="15" rx=".75"/><rect class="d" x="9.6" y="2.5" width="4" height="1.5" rx=".75"/><rect class="d" x="9.6" y="16" width="4" height="1.5" rx=".75"/>' },
  },
  // Bin.
  trash: {
    r: '<path d="M3.5 5h13M8 5a2 2 0 0 1 4 0M5 5l.85 10.65a2 2 0 0 0 2 1.85h4.3a2 2 0 0 0 2-1.85L15 5M8.5 8.5v5.5M11.5 8.5v5.5"/>',
    f: {
      solid: `<path ${N} d="M3.5 5h13"/><path d="M8 5a2 2 0 0 1 4 0zM5 5h10l-.85 10.65a2 2 0 0 1-2 1.85h-4.3a2 2 0 0 1-2-1.85z"/>`,
      cut: '<path d="M8.5 8.5v5.5M11.5 8.5v5.5"/>',
    },
    c: { hue: 'grey', m: '<path class="p" d="M4.75 6.25h10.5l-.85 9.4a2 2 0 0 1-2 1.85h-4.8a2 2 0 0 1-2-1.85z"/><path class="p" d="M7.5 4.5a2.5 2.5 0 0 1 5 0z"/><rect class="p" x="3" y="4.25" width="14" height="1.75" rx=".875"/><path class="l" fill="none" d="M8.5 8.75v5.5M11.5 8.75v5.5"/>' },
  },
  // Two sheets.
  copy: {
    r: '<rect x="6.5" y="6.5" width="11" height="11" rx="2"/><path d="M13.5 6.5v-2a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2"/>',
    f: {
      solid: `<rect x="6.5" y="6.5" width="11" height="11" rx="2"/><path ${N} d="M13.5 5v-.5a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2H5"/>`,
    },
    c: { hue: 'blue', hue2: 'sky', m: '<rect class="s" x="2" y="2" width="12" height="12" rx="2.5"/><rect class="p" x="6" y="6" width="12" height="12" rx="2.5"/>' },
  },
  // Chain link.
  link: {
    r: '<path d="M8 6H6a4 4 0 0 0 0 8h2M12 6h2a4 4 0 0 1 0 8h-2M7 10h6"/>',
    f: { solid: `<path ${N} stroke-width="1.75" d="M8 6H6a4 4 0 0 0 0 8h2M12 6h2a4 4 0 0 1 0 8h-2M7 10h6"/>` },
    c: { hue: 'blue', hue2: 'sky', m: '<path class="p" d="M8.75 5.25H6a4.75 4.75 0 0 0 0 9.5h2.75v-1.5H6a3.25 3.25 0 0 1 0-6.5h2.75zM11.25 5.25H14a4.75 4.75 0 0 1 0 9.5h-2.75v-1.5H14a3.25 3.25 0 0 0 0-6.5h-2.75z"/><rect class="s" x="6.25" y="9.2" width="7.5" height="1.6" rx=".8"/>' },
  },
  // Three linked nodes.
  share: {
    r: '<circle cx="14" cy="5" r="2"/><circle cx="6" cy="10" r="2"/><circle cx="14" cy="15" r="2"/><path d="M7.75 9 12.25 6.1M7.75 11l4.5 2.9"/>',
    f: {
      solid: `<circle cx="14" cy="5" r="2.25"/><circle cx="6" cy="10" r="2.25"/><circle cx="14" cy="15" r="2.25"/><path ${N} stroke-width="1.5" d="M7.75 9 12.25 6.1M7.75 11l4.5 2.9"/>`,
    },
    c: { hue: 'green', m: '<rect class="p" x="7.3" y="6.8" width="5.4" height="1.5" rx=".75" transform="rotate(-32.8 10 7.55)"/><rect class="p" x="7.3" y="11.7" width="5.4" height="1.5" rx=".75" transform="rotate(32.8 10 12.45)"/><circle class="p" cx="14" cy="5" r="2.5"/><circle class="p" cx="6" cy="10" r="2.5"/><circle class="p" cx="14" cy="15" r="2.5"/>' },
  },
  // Cloud with an up arrow (upload).
  cloud: {
    r: '<path d="M6 16a3.5 3.5 0 0 1-.6-6.95 4.6 4.6 0 0 1 9.2 0A3.5 3.5 0 0 1 14 16z"/><path d="M10 14V9.5M8 11.5l2-2 2 2"/>',
    f: {
      solid: '<path d="M6 16a3.5 3.5 0 0 1-.6-6.95 4.6 4.6 0 0 1 9.2 0A3.5 3.5 0 0 1 14 16z"/>',
      cut: `<path ${N} stroke-width="1.5" d="M10 14V9.75M8 11.75l2-2 2 2"/>`,
    },
    c: { hue: 'sky', m: '<path class="p" d="M6 16.5a4 4 0 0 1-.9-7.9 5 5 0 0 1 9.8 0A4 4 0 0 1 14 16.5z"/><path class="l" fill="none" stroke-width="1.6" d="M10 14V9.75M8 11.75l2-2 2 2"/>' },
  },
  // Clockwise arrow.
  retry: {
    r: '<path d="M16 10a6 6 0 1 1-1.76-4.24M14.5 2.5V6H11"/>',
    f: { solid: `<path ${N} stroke-width="1.75" d="M16 10a6 6 0 1 1-1.76-4.24M14.5 2.75V6H11.25"/>` },
    c: { hue: 'green', m: '<circle class="p" cx="10" cy="10" r="8"/><path class="l" fill="none" stroke-width="1.5" d="M14 10a4 4 0 1 1-1.17-2.83M13.25 4.75v2.42h-2.42"/>' },
  },
  x: {
    r: '<path d="M5 5l10 10M15 5 5 15"/>',
    f: { solid: `<path ${N} stroke-width="1.75" d="M5 5l10 10M15 5 5 15"/>` },
    c: { hue: 'red', m: '<circle class="p" cx="10" cy="10" r="8"/><path class="l" fill="none" stroke-width="1.6" d="M7.25 7.25l5.5 5.5M12.75 7.25l-5.5 5.5"/>' },
  },
  check: {
    r: '<path d="M4 10.5l3.75 3.75L16 6"/>',
    f: { solid: `<path ${N} stroke-width="1.75" d="M4 10.5l3.75 3.75L16 6"/>` },
    c: { hue: 'green', m: '<circle class="p" cx="10" cy="10" r="8"/><path class="l" fill="none" stroke-width="1.6" d="M6.5 10.25l2.5 2.5 4.75-5"/>' },
  },
  plus: {
    r: '<path d="M10 4v12M4 10h12"/>',
    f: { solid: `<path ${N} stroke-width="1.75" d="M10 4v12M4 10h12"/>` },
    c: { hue: 'blue', m: '<circle class="p" cx="10" cy="10" r="8"/><path class="l" fill="none" stroke-width="1.6" d="M10 6.25v7.5M6.25 10h7.5"/>' },
  },
  // Warning triangle.
  warn: {
    r: '<path d="M8.7 3.75a1.5 1.5 0 0 1 2.6 0l6.1 10.75a1.5 1.5 0 0 1-1.3 2.25H3.9a1.5 1.5 0 0 1-1.3-2.25z"/><path d="M10 7.75v4"/><circle cx="10" cy="14.1" r=".75" fill="currentColor" stroke="none"/>',
    f: {
      solid: '<path d="M8.7 3.75a1.5 1.5 0 0 1 2.6 0l6.1 10.75a1.5 1.5 0 0 1-1.3 2.25H3.9a1.5 1.5 0 0 1-1.3-2.25z"/>',
      cut: '<path stroke-width="1.5" d="M10 7.75v4"/><circle cx="10" cy="14.1" r=".9" stroke="none"/>',
    },
    c: { hue: 'yellow', m: '<path class="p" d="M8.48 3.5a1.75 1.75 0 0 1 3.04 0l6.25 11a1.75 1.75 0 0 1-1.52 2.6H3.75a1.75 1.75 0 0 1-1.52-2.6z"/><path class="d" fill="none" stroke-width="1.6" d="M10 7.5v4"/><circle class="d" cx="10" cy="14.1" r="1"/>' },
  },
  info: {
    r: '<circle cx="10" cy="10" r="7.5"/><circle cx="10" cy="6.75" r=".75" fill="currentColor" stroke="none"/><path d="M10 9v5"/>',
    f: {
      solid: '<circle cx="10" cy="10" r="7.5"/>',
      cut: '<circle cx="10" cy="6.75" r=".9" stroke="none"/><path stroke-width="1.5" d="M10 9.25v4.75"/>',
    },
    c: { hue: 'blue', m: '<circle class="p" cx="10" cy="10" r="8"/><circle class="l" cx="10" cy="6.5" r="1"/><path class="l" fill="none" stroke-width="1.6" d="M10 9.25v4.75"/>' },
  },
  // Vertical ellipsis.
  more: {
    r: '<circle cx="10" cy="4.5" r="1.25" fill="currentColor" stroke="none"/><circle cx="10" cy="10" r="1.25" fill="currentColor" stroke="none"/><circle cx="10" cy="15.5" r="1.25" fill="currentColor" stroke="none"/>',
    f: {
      solid: '<circle cx="10" cy="4.5" r="1.5" stroke="none"/><circle cx="10" cy="10" r="1.5" stroke="none"/><circle cx="10" cy="15.5" r="1.5" stroke="none"/>',
    },
    c: { hue: 'grey', m: '<circle class="p" cx="10" cy="4.25" r="1.75"/><circle class="p" cx="10" cy="10" r="1.75"/><circle class="p" cx="10" cy="15.75" r="1.75"/>' },
  },
  chev: {
    r: '<path d="M5 7.5l5 5 5-5"/>',
    f: { solid: `<path ${N} stroke-width="1.75" d="M5 7.5l5 5 5-5"/>` },
    c: { hue: 'grey', m: '<path class="p" d="M5.6 6.9 10 11.3l4.4-4.4a.85.85 0 0 1 1.2 1.2L10 13.7 4.4 8.1a.85.85 0 0 1 1.2-1.2z"/>' },
  },
  chevr: {
    r: '<path d="M7.5 5l5 5-5 5"/>',
    f: { solid: `<path ${N} stroke-width="1.75" d="M7.5 5l5 5-5 5"/>` },
    c: { hue: 'grey', m: '<path class="p" d="M6.9 5.6 11.3 10l-4.4 4.4a.85.85 0 0 0 1.2 1.2L13.7 10 8.1 4.4a.85.85 0 0 0-1.2 1.2z"/>' },
  },
  chevu: {
    r: '<path d="M5 12.5l5-5 5 5"/>',
    f: { solid: `<path ${N} stroke-width="1.75" d="M5 12.5l5-5 5 5"/>` },
    c: { hue: 'grey', m: '<path class="p" d="M5.6 13.1 10 8.7l4.4 4.4a.85.85 0 0 0 1.2-1.2L10 6.3l-5.6 5.6a.85.85 0 0 0 1.2 1.2z"/>' },
  },
  // Up and down carets.
  sort: {
    r: '<path d="M10 3.5l3.5 4.25h-7zM10 16.5l-3.5-4.25h7z"/>',
    f: { solid: '<path d="M10 3.5l3.5 4.25h-7zM10 16.5l-3.5-4.25h7z"/>' },
    c: { hue: 'blue', hue2: 'grey', m: '<path class="p" d="M9.43 3.15a.75.75 0 0 1 1.14 0l3.5 4.1a.75.75 0 0 1-.57 1.25h-7a.75.75 0 0 1-.57-1.25z"/><path class="s" d="M9.43 16.85a.75.75 0 0 0 1.14 0l3.5-4.1a.75.75 0 0 0-.57-1.25h-7a.75.75 0 0 0-.57 1.25z"/>' },
  },
  play: {
    r: '<path d="M5.5 4.4v11.2a1 1 0 0 0 1.5.86l9.3-5.6a1 1 0 0 0 0-1.72L7 3.54a1 1 0 0 0-1.5.86z"/>',
    f: { solid: '<path d="M5.5 4.4v11.2a1 1 0 0 0 1.5.86l9.3-5.6a1 1 0 0 0 0-1.72L7 3.54a1 1 0 0 0-1.5.86z"/>' },
    c: { hue: 'blue', m: '<path class="p" d="M5 4.4v11.2a1.5 1.5 0 0 0 2.27 1.29l9.3-5.6a1.5 1.5 0 0 0 0-2.58l-9.3-5.6A1.5 1.5 0 0 0 5 4.4z"/>' },
  },
  pause: {
    r: '<rect x="4.5" y="3.5" width="4" height="13" rx="1.5"/><rect x="11.5" y="3.5" width="4" height="13" rx="1.5"/>',
    f: {
      solid: '<rect x="4.5" y="3.5" width="4" height="13" rx="1.5"/><rect x="11.5" y="3.5" width="4" height="13" rx="1.5"/>',
    },
    c: { hue: 'blue', m: '<rect class="p" x="4" y="3" width="5" height="14" rx="1.75"/><rect class="p" x="11" y="3" width="5" height="14" rx="1.75"/>' },
  },
  // Open elsewhere: a frame with an arrow leaving it.
  open: {
    r: '<path d="M8.5 3.5h-3a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2v-3M11.5 3.5h5v5M16.5 3.5l-7 7"/>',
    f: { solid: `<path ${N} stroke-width="1.6" d="M8.5 3.5h-3a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2v-3M11.5 3.5h5v5M16.5 3.5l-7 7"/>` },
    c: { hue: 'blue', m: '<rect class="p" x="2" y="2" width="16" height="16" rx="2.5"/><path class="l" fill="none" stroke-width="1.6" d="M7.5 12.5l5-5M9 7.5h3.5V11"/>' },
  },
  speaker: {
    r: '<path d="M2.5 8A1.5 1.5 0 0 1 4 6.5h2l3.7-3.1a.6.6 0 0 1 .8.45v12.3a.6.6 0 0 1-.8.45L6 13.5H4A1.5 1.5 0 0 1 2.5 12z"/><path d="M13 7.5a3.5 3.5 0 0 1 0 5M15 5a7 7 0 0 1 0 10"/>',
    f: {
      solid: `<path d="M2.5 8A1.5 1.5 0 0 1 4 6.5h2l3.7-3.1a.6.6 0 0 1 .8.45v12.3a.6.6 0 0 1-.8.45L6 13.5H4A1.5 1.5 0 0 1 2.5 12z"/><path ${N} stroke-width="1.5" d="M13 7.5a3.5 3.5 0 0 1 0 5M15 5a7 7 0 0 1 0 10"/>`,
    },
    c: { hue: 'blue', hue2: 'sky', m: '<path class="p" d="M2 8a2 2 0 0 1 2-2h1.8l3.8-3.2a.75.75 0 0 1 1.2.6v13.2a.75.75 0 0 1-1.2.6L5.8 14H4a2 2 0 0 1-2-2z"/><path class="s" d="M13.53 6.97A4.25 4.25 0 0 1 13.53 13.03A.75.75 0 0 1 12.48 11.96A2.75 2.75 0 0 0 12.48 8.04A.75.75 0 0 1 13.53 6.97zM15.53 4.46A7.75 7.75 0 0 1 15.53 15.54A.75.75 0 0 1 14.48 14.46A6.25 6.25 0 0 0 14.48 5.54A.75.75 0 0 1 15.53 4.46z"/>' },
  },
  muted: {
    r: '<path d="M2.5 8A1.5 1.5 0 0 1 4 6.5h2l3.7-3.1a.6.6 0 0 1 .8.45v12.3a.6.6 0 0 1-.8.45L6 13.5H4A1.5 1.5 0 0 1 2.5 12z"/><path d="M13 8l4 4M17 8l-4 4"/>',
    f: {
      solid: `<path d="M2.5 8A1.5 1.5 0 0 1 4 6.5h2l3.7-3.1a.6.6 0 0 1 .8.45v12.3a.6.6 0 0 1-.8.45L6 13.5H4A1.5 1.5 0 0 1 2.5 12z"/><path ${N} stroke-width="1.5" d="M13 8l4 4M17 8l-4 4"/>`,
    },
    c: { hue: 'grey', hue2: 'red', m: '<path class="p" d="M2 8a2 2 0 0 1 2-2h1.8l3.8-3.2a.75.75 0 0 1 1.2.6v13.2a.75.75 0 0 1-1.2.6L5.8 14H4a2 2 0 0 1-2-2z"/><rect class="s" x="12" y="9.2" width="6.5" height="1.6" rx=".8" transform="rotate(45 15.25 10)"/><rect class="s" x="12" y="9.2" width="6.5" height="1.6" rx=".8" transform="rotate(-45 15.25 10)"/>' },
  },
  // Arrow back over a track.
  undo: {
    r: '<path d="M7 3.5 4 6.5l3 3M4 6.5h8.5a3.5 3.5 0 0 1 3.5 3.5v.5"/><rect x="3.5" y="13.5" width="13" height="3" rx="1.5"/>',
    f: {
      solid: `<path ${N} stroke-width="1.5" d="M7 3.5 4 6.5l3 3M4 6.5h8.5a3.5 3.5 0 0 1 3.5 3.5v.5"/><rect x="3.5" y="13.5" width="13" height="3" rx="1.5"/>`,
    },
    c: { hue: 'blue', hue2: 'grey', m: '<rect class="s" x="3" y="13" width="14" height="4" rx="2"/><path class="p" d="M4.5 5.7h8A4.3 4.3 0 0 1 16.8 10v.5a.8.8 0 0 1-1.6 0V10a2.7 2.7 0 0 0-2.7-2.7h-8zM7.57 4.07 5.13 6.5l2.44 2.43a.8.8 0 0 1-1.14 1.14L2.87 6.5l3.56-3.57a.8.8 0 0 1 1.14 1.14z"/>' },
  },
  redo: {
    r: '<path d="M13 3.5l3 3-3 3M16 6.5H7.5A3.5 3.5 0 0 0 4 10v.5"/><rect x="3.5" y="13.5" width="13" height="3" rx="1.5"/>',
    f: {
      solid: `<path ${N} stroke-width="1.5" d="M13 3.5l3 3-3 3M16 6.5H7.5A3.5 3.5 0 0 0 4 10v.5"/><rect x="3.5" y="13.5" width="13" height="3" rx="1.5"/>`,
    },
    c: { hue: 'blue', hue2: 'grey', m: '<rect class="s" x="3" y="13" width="14" height="4" rx="2"/><path class="p" d="M15.5 5.7h-8A4.3 4.3 0 0 0 3.2 10v.5a.8.8 0 0 0 1.6 0V10a2.7 2.7 0 0 1 2.7-2.7h8zM12.43 4.07 14.87 6.5l-2.44 2.43a.8.8 0 0 0 1.14 1.14l3.56-3.57-3.56-3.57a.8.8 0 0 0-1.14 1.14z"/>' },
  },
  // In point: a bracket opening the kept part of the track.
  'mark-in': {
    r: '<path d="M9 4.5H7v11h2M5 8H4a1.5 1.5 0 0 0-1.5 1.5v1A1.5 1.5 0 0 0 4 12h1M9.5 8H16a1.5 1.5 0 0 1 1.5 1.5v1A1.5 1.5 0 0 1 16 12H9.5z"/>',
    f: {
      solid: `<path ${N} stroke-width="1.5" d="M9 4.5H7v11h2"/><path ${N} d="M5 8H4a1.5 1.5 0 0 0-1.5 1.5v1A1.5 1.5 0 0 0 4 12h1"/><path d="M9.5 8H16a1.5 1.5 0 0 1 1.5 1.5v1A1.5 1.5 0 0 1 16 12H9.5z"/>`,
    },
    c: { hue: 'teal', hue2: 'grey', m: '<path class="s" d="M5.25 7.5H4a2 2 0 0 0-2 2v1a2 2 0 0 0 2 2h1.25z"/><path class="p" d="M9.25 7.5H16a2 2 0 0 1 2 2v1a2 2 0 0 1-2 2H9.25z"/><path class="p" d="M7 3.5h2a.75.75 0 0 1 0 1.5H7.75v10H9a.75.75 0 0 1 0 1.5H7a.75.75 0 0 1-.75-.75V4.25A.75.75 0 0 1 7 3.5z"/>' },
  },
  // Out point: the kept part ends at the bracket.
  'mark-out': {
    r: '<path d="M11 4.5h2v11h-2M15 8h1a1.5 1.5 0 0 1 1.5 1.5v1A1.5 1.5 0 0 1 16 12h-1M10.5 8H4a1.5 1.5 0 0 0-1.5 1.5v1A1.5 1.5 0 0 0 4 12h6.5z"/>',
    f: {
      solid: `<path ${N} stroke-width="1.5" d="M11 4.5h2v11h-2"/><path ${N} d="M15 8h1a1.5 1.5 0 0 1 1.5 1.5v1A1.5 1.5 0 0 1 16 12h-1"/><path d="M10.5 8H4a1.5 1.5 0 0 0-1.5 1.5v1A1.5 1.5 0 0 0 4 12h6.5z"/>`,
    },
    c: { hue: 'teal', hue2: 'grey', m: '<path class="s" d="M14.75 7.5H16a2 2 0 0 1 2 2v1a2 2 0 0 1-2 2h-1.25z"/><path class="p" d="M10.75 7.5H4a2 2 0 0 0-2 2v1a2 2 0 0 0 2 2h6.75z"/><path class="p" d="M13 3.5h-2a.75.75 0 0 0 0 1.5h1.25v10H11a.75.75 0 0 0 0 1.5h2a.75.75 0 0 0 .75-.75V4.25A.75.75 0 0 0 13 3.5z"/>' },
  },
  crop: {
    r: '<path d="M6 2.5V12a2 2 0 0 0 2 2h9.5M2.5 6H12a2 2 0 0 1 2 2v9.5"/>',
    f: { solid: `<path ${N} stroke-width="1.75" d="M6 2.75V12a2 2 0 0 0 2 2h9.25M2.75 6H12a2 2 0 0 1 2 2v9.25"/>` },
    c: { hue: 'teal', hue2: 'blue', m: '<path class="s" d="M2.75 6.75a.75.75 0 0 1 0-1.5H12A2.75 2.75 0 0 1 14.75 8v9.25a.75.75 0 0 1-1.5 0V8c0-.69-.56-1.25-1.25-1.25z"/><path class="p" d="M5.25 2.75a.75.75 0 0 1 1.5 0V12c0 .69.56 1.25 1.25 1.25h9.25a.75.75 0 0 1 0 1.5H8A2.75 2.75 0 0 1 5.25 12z"/>' },
  },

  // ── New: settings rows and breadcrumb ──

  // Painter's palette (colour theme).
  palette: {
    r: '<path d="M10 2.5a7.5 7.5 0 0 0 0 15c1.1 0 1.8-.75 1.8-1.7 0-.45-.17-.85-.47-1.17-.3-.3-.48-.7-.48-1.15 0-.95.77-1.68 1.72-1.68H14a3.5 3.5 0 0 0 3.5-3.5C17.5 5.5 14.2 2.5 10 2.5z"/><circle cx="6.25" cy="10.25" r="1" fill="currentColor" stroke="none"/><circle cx="7.25" cy="6.6" r="1" fill="currentColor" stroke="none"/><circle cx="10.9" cy="5.6" r="1" fill="currentColor" stroke="none"/><circle cx="14" cy="7.6" r="1" fill="currentColor" stroke="none"/>',
    f: {
      solid: '<path d="M10 2.5a7.5 7.5 0 0 0 0 15c1.1 0 1.8-.75 1.8-1.7 0-.45-.17-.85-.47-1.17-.3-.3-.48-.7-.48-1.15 0-.95.77-1.68 1.72-1.68H14a3.5 3.5 0 0 0 3.5-3.5C17.5 5.5 14.2 2.5 10 2.5z"/>',
      cut: '<circle cx="6.25" cy="10.25" r="1.1" stroke="none"/><circle cx="7.25" cy="6.6" r="1.1" stroke="none"/><circle cx="10.9" cy="5.6" r="1.1" stroke="none"/><circle cx="14" cy="7.6" r="1.1" stroke="none"/>',
    },
    c: { hue: 'yellow', hue2: 'pink', m: '<path class="p" d="M10 2a8 8 0 0 0 0 16c1.35 0 2.2-.9 2.2-2 0-.5-.2-.95-.5-1.3-.27-.3-.45-.65-.45-1.05 0-.8.65-1.4 1.45-1.4H14a4 4 0 0 0 4-4C18 5.4 14.4 2 10 2z"/><circle class="s" cx="6.25" cy="10.25" r="1.25"/><circle class="d" cx="7.25" cy="6.6" r="1.25"/><circle class="l" cx="10.9" cy="5.6" r="1.25"/><circle class="s" cx="14" cy="7.6" r="1.25"/>' },
  },
  // Power (start with Windows).
  power: {
    r: '<path d="M10 2.5V9M6.5 5a6.5 6.5 0 1 0 7 0"/>',
    f: { solid: `<path ${N} stroke-width="1.75" d="M10 2.75V9M6.5 5a6.5 6.5 0 1 0 7 0"/>` },
    c: { hue: 'green', m: '<circle class="p" cx="10" cy="10" r="8"/><path class="l" fill="none" stroke-width="1.5" d="M10 5.25v4.25M7.4 6.9a4.1 4.1 0 1 0 5.2 0"/>' },
  },
  clipboard: {
    r: '<path d="M7 4H6.5a2 2 0 0 0-2 2v9.5a2 2 0 0 0 2 2h7a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2H13"/><rect x="7.5" y="2.5" width="5" height="3" rx="1"/>',
    f: {
      solid: '<path stroke="none" d="M6.25 3.5h.25A2.5 2.5 0 0 0 4 6v9.5A2.5 2.5 0 0 0 6.5 18h7a2.5 2.5 0 0 0 2.5-2.5V6a2.5 2.5 0 0 0-2.5-2.5h.25V6a.75.75 0 0 1-.75.75H7a.75.75 0 0 1-.75-.75z"/><rect stroke="none" x="7" y="2" width="6" height="4" rx="1.5"/>',
    },
    c: { hue: 'orange', hue2: 'grey', m: '<rect class="p" x="4" y="3.5" width="12" height="14.5" rx="2.5"/><rect class="l" x="6.25" y="6.75" width="7.5" height="9" rx="1"/><rect class="s" x="7" y="2" width="6" height="4" rx="1.5"/>' },
  },
  // Stopwatch (buffer duration).
  timer: {
    r: '<circle cx="10" cy="11" r="6"/><path d="M10 11V7.75M8.25 2.5h3.5M10 2.5V5M15 5.5l1-1"/>',
    f: {
      solid: `<circle cx="10" cy="11" r="6"/><path ${N} stroke-width="1.5" d="M8.25 2.5h3.5M10 2.5V5M15 5.5l1-1"/>`,
      cut: '<path stroke-width="1.5" d="M10 11.25V7.75"/>',
    },
    c: { hue: 'teal', hue2: 'grey', m: '<rect class="s" x="8" y="1.75" width="4" height="1.75" rx=".875"/><rect class="s" x="9.25" y="3" width="1.5" height="2.5"/><rect class="s" x="14.6" y="3.9" width="2.4" height="1.5" rx=".75" transform="rotate(45 15.8 4.65)"/><circle class="p" cx="10" cy="11" r="6.75"/><circle class="l" cx="10" cy="11" r="5"/><path class="d" fill="none" stroke-width="1.5" d="M10 11V7.5"/><circle class="d" cx="10" cy="11" r="1.1"/>' },
  },
  // Display (resolution).
  monitor: {
    r: '<rect x="2.5" y="3" width="15" height="10.5" rx="2"/><path d="M10 13.5v3M7 16.5h6"/>',
    f: {
      solid: `<rect x="2.5" y="3" width="15" height="10.5" rx="2"/><path ${N} stroke-width="1.5" d="M10 13.5v3M7 16.5h6"/>`,
    },
    c: { hue: 'blue', hue2: 'grey', m: '<rect class="s" x="9.25" y="13" width="1.5" height="3.5"/><rect class="s" x="6.5" y="15.75" width="7" height="1.75" rx=".875"/><rect class="s" x="2" y="2.5" width="16" height="11.5" rx="2"/><rect class="p" x="3.25" y="3.75" width="13.5" height="9" rx="1.25"/>' },
  },
  // Film strip (frames per second).
  film: {
    r: '<rect x="3.5" y="2.5" width="13" height="15" rx="2"/><path d="M6.5 2.5v15M13.5 2.5v15M3.5 6.25h3M3.5 10h3M3.5 13.75h3M13.5 6.25h3M13.5 10h3M13.5 13.75h3"/>',
    f: {
      solid: '<rect x="3.5" y="2.5" width="13" height="15" rx="2"/>',
      cut: '<path d="M6.5 2v16M13.5 2v16M3 6.25h3.5M3 10h3.5M3 13.75h3.5M13.5 6.25H17M13.5 10H17M13.5 13.75H17"/>',
    },
    c: { hue: 'grey', hue2: 'sky', m: '<rect class="p" x="3" y="2" width="14" height="16" rx="2"/><rect class="s" x="7.25" y="3.25" width="5.5" height="6.25" rx=".75"/><rect class="s" x="7.25" y="10.5" width="5.5" height="6.25" rx=".75"/><path class="l" d="M4.25 4h1.5v1.5h-1.5zM4.25 7.5h1.5V9h-1.5zM4.25 11h1.5v1.5h-1.5zM4.25 14.5h1.5V16h-1.5zM14.25 4h1.5v1.5h-1.5zM14.25 7.5h1.5V9h-1.5zM14.25 11h1.5v1.5h-1.5zM14.25 14.5h1.5V16h-1.5z"/>' },
  },
  // Processor (codec).
  chip: {
    r: '<rect x="5.5" y="5.5" width="9" height="9" rx="1.5"/><rect x="8" y="8" width="4" height="4" rx=".5"/><path d="M8 2.5v3M12 2.5v3M8 14.5v3M12 14.5v3M2.5 8h3M2.5 12h3M14.5 8h3M14.5 12h3"/>',
    f: {
      solid: `<rect x="5.5" y="5.5" width="9" height="9" rx="1.5"/><path ${N} stroke-width="1.25" d="M8 2.5v3M12 2.5v3M8 14.5v3M12 14.5v3M2.5 8h3M2.5 12h3M14.5 8h3M14.5 12h3"/>`,
      cut: `<rect ${N} x="8" y="8" width="4" height="4" rx=".5"/>`,
    },
    c: { hue: 'teal', hue2: 'grey', m: '<rect class="s" x="7.25" y="2" width="1.5" height="16" rx=".75"/><rect class="s" x="11.25" y="2" width="1.5" height="16" rx=".75"/><rect class="s" x="2" y="7.25" width="16" height="1.5" rx=".75"/><rect class="s" x="2" y="11.25" width="16" height="1.5" rx=".75"/><rect class="p" x="5" y="5" width="10" height="10" rx="2"/><rect class="d" x="7.75" y="7.75" width="4.5" height="4.5" rx=".75"/>' },
  },
  // Microphone.
  mic: {
    r: '<rect x="7" y="2.5" width="6" height="9" rx="3"/><path d="M4.5 9.5a5.5 5.5 0 0 0 11 0M10 15v2.5"/>',
    f: {
      solid: `<rect x="7" y="2.5" width="6" height="9" rx="3"/><path ${N} stroke-width="1.5" d="M4.5 9.5a5.5 5.5 0 0 0 11 0M10 15v2.5"/>`,
    },
    c: { hue: 'grey', m: '<path class="s" d="M3.75 9.5a.75.75 0 0 1 1.5 0 4.75 4.75 0 0 0 9.5 0 .75.75 0 0 1 1.5 0 6.25 6.25 0 0 1-12.5 0z"/><rect class="s" x="9.25" y="15" width="1.5" height="3" rx=".75"/><rect class="p" x="6.5" y="2" width="7" height="10" rx="3.5"/><path class="l" fill="none" d="M8.5 5h3M8.5 7.25h3"/>' },
  },
  // Headset with a boom mic (voice chat).
  headset: {
    r: '<path d="M3.5 12V9.5a6.5 6.5 0 0 1 13 0V12"/><rect x="3.5" y="10.5" width="3" height="5" rx="1.25"/><rect x="13.5" y="10.5" width="3" height="5" rx="1.25"/><path d="M15 15.5v.5a1.5 1.5 0 0 1-1.5 1.5h-2"/>',
    f: {
      solid: `<path ${N} stroke-width="1.5" d="M3.5 12V9.5a6.5 6.5 0 0 1 13 0V12M15 15.5v.5a1.5 1.5 0 0 1-1.5 1.5h-2"/><rect x="3.5" y="10.5" width="3" height="5" rx="1.25"/><rect x="13.5" y="10.5" width="3" height="5" rx="1.25"/>`,
    },
    c: { hue: 'purple', m: '<path class="s" d="M3.25 12V9.5a6.75 6.75 0 0 1 13.5 0V12h-1.5V9.5a5.25 5.25 0 0 0-10.5 0V12zM14.25 15.5h1.5v.5a2.25 2.25 0 0 1-2.25 2.25h-1.75a.75.75 0 0 1 0-1.5h1.75a.75.75 0 0 0 .75-.75z"/><rect class="p" x="3" y="10" width="4" height="6.5" rx="1.5"/><rect class="p" x="13" y="10" width="4" height="6.5" rx="1.5"/>' },
  },
  // Globe (server address, language).
  globe: {
    r: '<circle cx="10" cy="10" r="7.5"/><ellipse cx="10" cy="10" rx="3" ry="7.5"/><path d="M3 7.5h14M3 12.5h14"/>',
    f: {
      solid: '<circle cx="10" cy="10" r="7.5"/>',
      cut: `<ellipse ${N} cx="10" cy="10" rx="3" ry="7.5"/><path d="M2 7.5h16M2 12.5h16"/>`,
    },
    c: { hue: 'blue', m: '<circle class="p" cx="10" cy="10" r="8"/><ellipse class="l" fill="none" cx="10" cy="10" rx="3" ry="8"/><path class="l" fill="none" d="M2.6 7.5h14.8M2.6 12.5h14.8"/>' },
  },
  // Arrow down into a tray.
  import: {
    r: '<path d="M2.5 12.5v2a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-2M10 3v9.5M6.5 9l3.5 3.5L13.5 9"/>',
    f: { solid: `<path ${N} stroke-width="1.6" d="M2.75 12.5v2a2 2 0 0 0 2 2h10.5a2 2 0 0 0 2-2v-2M10 3.25v9.25M6.5 9l3.5 3.5L13.5 9"/>` },
    c: { hue: 'blue', hue2: 'grey', m: '<path class="s" d="M2 12.5a.75.75 0 0 1 1.5 0v2A1.5 1.5 0 0 0 5 16h10a1.5 1.5 0 0 0 1.5-1.5v-2a.75.75 0 0 1 1.5 0v2a3 3 0 0 1-3 3H5a3 3 0 0 1-3-3z"/><rect class="p" x="9.15" y="2.5" width="1.7" height="9.5" rx=".85"/><path class="p" d="M7.1 8.4 10 11.3l2.9-2.9a.85.85 0 0 1 1.2 1.2L10 13.7 5.9 9.6a.85.85 0 0 1 1.2-1.2z"/>' },
  },
  // Account.
  person: {
    r: '<circle cx="10" cy="6" r="3.5"/><path d="M5 11.5h10a2 2 0 0 1 2 2c0 2.3-2.6 4-7 4s-7-1.7-7-4a2 2 0 0 1 2-2z"/>',
    f: { solid: '<circle cx="10" cy="6" r="3.5"/><path d="M5 11.5h10a2 2 0 0 1 2 2c0 2.3-2.6 4-7 4s-7-1.7-7-4a2 2 0 0 1 2-2z"/>' },
    c: { hue: 'blue', hue2: 'sky', m: '<path class="s" d="M5 11h10a2.5 2.5 0 0 1 2.5 2.5c0 2.6-2.9 4.5-7.5 4.5s-7.5-1.9-7.5-4.5A2.5 2.5 0 0 1 5 11z"/><circle class="p" cx="10" cy="6" r="4"/>' },
  },
  // Key (upload token).
  key: {
    r: '<circle cx="12.5" cy="7.5" r="4.5"/><circle cx="13.75" cy="6.25" r="1" fill="currentColor" stroke="none"/><path d="M9.3 10.7 3.5 16.5M5.5 14.5l1.75 1.75M7.5 12.5l1.25 1.25"/>',
    f: {
      solid: `<circle cx="12.5" cy="7.5" r="4.5"/><path ${N} stroke-width="1.5" d="M9.3 10.7 3.5 16.5M5.5 14.5l1.75 1.75M7.5 12.5l1.25 1.25"/>`,
      cut: '<circle cx="13.75" cy="6.25" r="1.15" stroke="none"/>',
    },
    c: { hue: 'yellow', m: '<rect class="p" x="1.9" y="12.75" width="9" height="1.7" rx=".85" transform="rotate(-45 6.4 13.6)"/><rect class="p" x="5" y="14.6" width="2.75" height="1.55" rx=".75" transform="rotate(45 6.375 15.375)"/><rect class="p" x="7.03" y="12.35" width="2.2" height="1.55" rx=".75" transform="rotate(45 8.125 13.125)"/><circle class="p" cx="12.5" cy="7.5" r="4.75"/><circle class="d" cx="13.75" cy="6.25" r="1.2"/>' },
  },
  // Eye (visibility).
  eye: {
    r: '<path d="M2.5 10C4 6.8 6.8 4.75 10 4.75S16 6.8 17.5 10C16 13.2 13.2 15.25 10 15.25S4 13.2 2.5 10z"/><circle cx="10" cy="10" r="2.75"/>',
    f: {
      solid: '<path d="M2.5 10C4 6.8 6.8 4.75 10 4.75S16 6.8 17.5 10C16 13.2 13.2 15.25 10 15.25S4 13.2 2.5 10z"/>',
      cut: `<circle ${N} stroke-width="1.25" cx="10" cy="10" r="2.75"/>`,
    },
    c: { hue: 'sky', hue2: 'blue', m: '<path class="p" d="M2 10C3.6 6.5 6.6 4.25 10 4.25S16.4 6.5 18 10c-1.6 3.5-4.6 5.75-8 5.75S3.6 13.5 2 10z"/><circle class="s" cx="10" cy="10" r="3.25"/><circle class="d" cx="10" cy="10" r="1.5"/><circle class="l" cx="11.1" cy="8.9" r=".75"/>' },
  },
  // Plug (test the connection).
  plug: {
    r: '<path d="M7.5 2.5v4M12.5 2.5v4M5 6.5h10v3a5 5 0 0 1-10 0zM10 14.5v3"/>',
    f: {
      solid: `<path d="M5 6.5h10v3a5 5 0 0 1-10 0z"/><path ${N} stroke-width="1.5" d="M7.5 2.75v3.75M12.5 2.75v3.75M10 14.5v3"/>`,
    },
    c: { hue: 'green', hue2: 'grey', m: '<rect class="s" x="6.75" y="2" width="1.5" height="5" rx=".75"/><rect class="s" x="11.75" y="2" width="1.5" height="5" rx=".75"/><rect class="s" x="9.25" y="14" width="1.5" height="4" rx=".75"/><path class="p" d="M4.5 6h11v3.5a5.5 5.5 0 0 1-11 0z"/>' },
  },
  // Speedometer (bit rate, upload speed).
  gauge: {
    r: '<path d="M3.37 15.5a7.5 7.5 0 1 1 13.26 0"/><path d="M10 12l3.25-3.5"/><circle cx="10" cy="12" r="1.25" fill="currentColor" stroke="none"/>',
    f: {
      solid: '<path d="M3.37 15.5a7.5 7.5 0 1 1 13.26 0z"/>',
      cut: '<path stroke-width="1.5" d="M10 12l3.25-3.5"/><circle cx="10" cy="12" r="1.5" stroke="none"/>',
    },
    c: { hue: 'orange', m: '<path class="p" d="M3.07 16A8 8 0 1 1 16.93 16z"/><path class="l" fill="none" stroke-width="1.6" d="M10 12l3.25-3.5"/><circle class="l" cx="10" cy="12" r="1.4"/>' },
  },
  // Document with a folded corner (file size).
  file: {
    r: '<path d="M11 2.5H6a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V7.5zM11 2.5V6a1.5 1.5 0 0 0 1.5 1.5H16"/>',
    f: {
      solid: '<path d="M11 2.5H6a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V7.5z"/>',
      cut: `<path ${N} d="M11 2V6a1.5 1.5 0 0 0 1.5 1.5H16.5"/>`,
    },
    c: { hue: 'blue', hue2: 'sky', m: '<path class="p" d="M11.5 2H6a2.5 2.5 0 0 0-2.5 2.5v11A2.5 2.5 0 0 0 6 18h8a2.5 2.5 0 0 0 2.5-2.5V7z"/><path class="s" d="M11.5 2v3.5A1.5 1.5 0 0 0 13 7h3.5z"/>' },
  },
  // Back arrow (title bar).
  back: {
    r: '<path d="M9 4.5 3.5 10 9 15.5M3.5 10h13"/>',
    f: { solid: `<path ${N} stroke-width="1.75" d="M9 4.5 3.5 10 9 15.5M3.75 10h12.75"/>` },
    c: { hue: 'grey', m: '<rect class="p" x="3.5" y="9.15" width="13.75" height="1.7" rx=".85"/><path class="p" d="M9.6 5.1 4.7 10l4.9 4.9a.85.85 0 0 1-1.2 1.2L2.3 10l6.1-6.1a.85.85 0 0 1 1.2 1.2z"/>' },
  },
  // A puzzle piece, a knob on its top and on its right (« Add-ons »).
  puzzle: {
    r: '<path d="M3.5 8.5a1 1 0 0 1 1-1h2a2 2 0 1 1 4 0h2a1 1 0 0 1 1 1v2a2 2 0 1 1 0 4v2a1 1 0 0 1-1 1h-8a1 1 0 0 1-1-1z"/>',
    f: { solid: '<path d="M3.5 8.5a1 1 0 0 1 1-1h2a2 2 0 1 1 4 0h2a1 1 0 0 1 1 1v2a2 2 0 1 1 0 4v2a1 1 0 0 1-1 1h-8a1 1 0 0 1-1-1z"/>' },
    c: { hue: 'purple', hue2: 'pink', m: '<path class="p" d="M3 8.5A1.5 1.5 0 0 1 4.5 7h1.6a2.4 2.4 0 1 1 4.8 0h1.6A1.5 1.5 0 0 1 14 8.5v1.6a2.4 2.4 0 1 1 0 4.8v1.6a1.5 1.5 0 0 1-1.5 1.5h-8A1.5 1.5 0 0 1 3 16.5z"/><circle class="s" cx="8.5" cy="7" r="2.4"/><circle class="s" cx="14" cy="12.5" r="2.4"/>' },
  },
  // A shopping bag with its handle (« Store »).
  store: {
    r: '<path d="M4.5 7.5h11l-.8 8.6a1.5 1.5 0 0 1-1.5 1.4H6.8a1.5 1.5 0 0 1-1.5-1.4z"/><path d="M7.5 9.5V6a2.5 2.5 0 0 1 5 0v3.5"/>',
    f: {
      solid: `<path d="M4.5 7.5h11l-.8 8.6a1.5 1.5 0 0 1-1.5 1.4H6.8a1.5 1.5 0 0 1-1.5-1.4z"/><path ${N} d="M7.5 7.5V6a2.5 2.5 0 0 1 5 0v1.5"/>`,
      cut: '<path stroke-width="1.25" d="M7.5 7.5v2M12.5 7.5v2"/>',
    },
    c: { hue: 'orange', hue2: 'yellow', m: '<path class="p" d="M4 7h12l-.85 9.15A2 2 0 0 1 13.16 18H6.84a2 2 0 0 1-1.99-1.85z"/><path class="d" fill="none" stroke-width="1.5" d="M7.5 9.5V6a2.5 2.5 0 0 1 5 0v3.5"/>' },
  },
  // A clock (an evening of play).
  sessions: {
    r: '<circle cx="10" cy="10" r="7.5"/><path d="M10 5.75V10l2.75 1.75"/>',
    f: {
      solid: '<circle cx="10" cy="10" r="7.5"/>',
      cut: '<path stroke-width="1.5" d="M10 5.75V10l2.75 1.75"/>',
    },
    c: { hue: 'purple', hue2: 'pink', m: '<circle class="p" cx="10" cy="10" r="8"/><circle class="l" cx="10" cy="10" r="6"/><path class="d" fill="none" stroke-width="1.5" d="M10 6v4l2.5 1.6"/>' },
  },
} satisfies Record<string, FluentIcon>
