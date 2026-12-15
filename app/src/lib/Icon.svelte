<script lang="ts" module>
  // The icons (16 × 16; docs/design/icons/duotone.html). Two colours: the
  // ink (stroke and small solid details) is the text colour; the tint
  // (class "t": a filled area, class "h": a halo stroke) is `--tint` at
  // `--tint-o`, both set by the theme. At rest the tint is off and the
  // icons are one colour, so every drawing must read from its ink alone;
  // an icon in a selected control turns duotone (see the style below).
  const PATHS = {
    lib: '<rect class="t" stroke="none" x="2.5" y="6" width="11" height="7.5" rx="1"/><rect x="1.5" y="2.5" width="13" height="3.5" rx=".8"/><path d="M2.5 6v6.5a1 1 0 0 0 1 1h9a1 1 0 0 0 1-1V6M6.5 8.5h3"/>',
    all: '<rect class="t" x="2" y="2" width="5" height="5" rx="1"/><rect x="9" y="2" width="5" height="5" rx="1"/><rect x="2" y="9" width="5" height="5" rx="1"/><rect class="t" x="9" y="9" width="5" height="5" rx="1"/>',
    scissors: '<circle class="t" cx="3.9" cy="3.9" r="1.7"/><circle class="t" cx="3.9" cy="8.5" r="1.7"/><path d="M5.4 4.8l8.1 4.4M5.4 7.6l8.1-4.4M2.2 13.2h2M7 13.2h2M11.8 13.2h2"/>',
    game: '<rect class="t" x="3.5" y="1.5" width="9" height="13" rx="1.5"/><rect x="5.5" y="3.5" width="5" height="4" rx=".5"/><path d="M6.4 9.4v2.2M5.3 10.5h2.2"/><circle cx="10.2" cy="10.5" r=".95" fill="currentColor" stroke="none"/>',
    gear: '<path d="M4 2v2.3M4 7.7V14M8 2v6.3M8 11.7V14M12 2v1.3M12 6.7V14"/><circle class="t" cx="4" cy="6" r="1.7"/><circle class="t" cx="8" cy="10" r="1.7"/><circle class="t" cx="12" cy="5" r="1.7"/>',
    home: '<path class="t" stroke="none" d="M1.5 5.5h13v6.8a1.2 1.2 0 0 1-1.2 1.2H2.7a1.2 1.2 0 0 1-1.2-1.2z"/><rect x="1.5" y="2.5" width="13" height="11" rx="1.2"/><path d="M1.5 5.5h13M3.6 4h.01M5.2 4h.01"/>',
    kbd: '<rect class="t" x="6.4" y="3" width="3.2" height="3.2" rx=".6"/><rect x="1.5" y="8.6" width="3.2" height="3.2" rx=".6"/><rect x="6.4" y="8.6" width="3.2" height="3.2" rx=".6"/><rect x="11.3" y="8.6" width="3.2" height="3.2" rx=".6"/>',
    vid: '<rect class="t" x="1.5" y="4" width="9.5" height="8" rx="1.5"/><path d="M11 6.8l2.9-1.7a.4.4 0 0 1 .6.35v5.1a.4.4 0 0 1-.6.35L11 9.2"/>',
    clip: '<rect class="t" x="1.5" y="1.5" width="13" height="9" rx="1.5"/><path d="M6.8 3.8v4.4L10.3 6z" fill="currentColor" stroke="none"/><path class="h" d="M2 13.5h12"/><path stroke-width=".8" d="M8 13.5h6"/><path d="M2 13.5h5"/><circle cx="7" cy="13.5" r="1.5" fill="currentColor" stroke="none"/>',
    cam: '<path class="t" d="M1.5 6A1.5 1.5 0 0 1 3 4.5h1.8L6 2.5h4l1.2 2H13A1.5 1.5 0 0 1 14.5 6v6a1.5 1.5 0 0 1-1.5 1.5H3A1.5 1.5 0 0 1 1.5 12z"/><circle cx="8" cy="8.8" r="2.5"/>',
    folder: '<path class="t" d="M1.5 4a1 1 0 0 1 1-1h3.6l1.5 1.5h5.9a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1z"/>',
    tiles: '<rect class="t" x="1.5" y="1.5" width="5.5" height="5.5" rx="1"/><rect x="9" y="1.5" width="5.5" height="5.5" rx="1"/><rect x="1.5" y="9" width="5.5" height="5.5" rx="1"/><rect class="t" x="9" y="9" width="5.5" height="5.5" rx="1"/>',
    image: '<rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><path class="t" stroke="none" d="M14.5 11l-4-3.5-6.5 6h9a1.5 1.5 0 0 0 1.5-1.5z"/><path d="M14.5 11l-4-3.5-6.5 6"/><circle cx="5.5" cy="6.2" r="1.3"/>',
    list: '<rect class="t" x="1.5" y="1.5" width="13" height="13" rx="1.5"/><path d="M4.5 5h0M6.5 5h5M4.5 8h0M6.5 8h5M4.5 11h0M6.5 11h5"/>',
    details: '<path class="t" stroke="none" d="M1.5 4A1.5 1.5 0 0 1 3 2.5h10A1.5 1.5 0 0 1 14.5 4v2.2h-13z"/><rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><path d="M1.5 6.2h13M1.5 9.8h13M5.5 2.5v11"/>',
    search: '<circle class="t" cx="6.8" cy="6.8" r="4.8"/><path d="M10.3 10.3l4.2 4.2"/><path d="M4.4 6.4a2.5 2.5 0 0 1 2-2"/>',
    rename: '<rect class="t" stroke="none" x="1.5" y="4.5" width="13" height="7" rx="1.5"/><path d="M8.5 4.5H3A1.5 1.5 0 0 0 1.5 6v4A1.5 1.5 0 0 0 3 11.5h5.5M11.5 4.5H13A1.5 1.5 0 0 1 14.5 6v4a1.5 1.5 0 0 1-1.5 1.5h-1.5"/><path d="M4 8h2.5"/><path d="M10 2.5v11M8.8 2.5h2.4M8.8 13.5h2.4"/>',
    trash: '<path class="t" stroke="none" d="M4 4l.65 8.5a1 1 0 0 0 1 .95h4.7a1 1 0 0 0 1-.95L12 4z"/><path d="M2.5 4h11M6 4V2.5h4V4M4 4l.65 8.5a1 1 0 0 0 1 .95h4.7a1 1 0 0 0 1-.95L12 4"/><path d="M6.8 6.5v4.5M9.2 6.5v4.5"/>',
    copy: '<rect class="t" x="5.5" y="5.5" width="8" height="8" rx="1.2"/><path d="M10.5 5.5v-2a1 1 0 0 0-1-1h-6a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2"/>',
    link: '<path class="t" stroke="none" d="M6.5 5h-2a3 3 0 0 0 0 6h2zM9.5 5h2a3 3 0 0 1 0 6h-2z"/><path d="M6.5 5h-2a3 3 0 0 0 0 6h2M9.5 5h2a3 3 0 0 1 0 6h-2M5.5 8h5"/>',
    share: '<circle class="t" cx="11.5" cy="4" r="1.8"/><circle class="t" cx="4.5" cy="8" r="1.8"/><circle class="t" cx="11.5" cy="12" r="1.8"/><path d="M6.1 7.1l3.8-2.2M6.1 8.9l3.8 2.2"/>',
    cloud: '<path class="t" stroke="none" d="M4.5 12.5h7.2a2.8 2.8 0 0 0 .3-5.6A4 4 0 0 0 4.3 7a2.8 2.8 0 0 0 .2 5.5z"/><path d="M5 12.5h-.5a2.8 2.8 0 0 1-.2-5.5A4 4 0 0 1 12 6.9a2.8 2.8 0 0 1-.5 5.6H11"/><path d="M8 13.5V8.5M6 10.5l2-2 2 2"/>',
    retry: '<circle class="t" stroke="none" cx="8" cy="8" r="5"/><path d="M13 8a5 5 0 1 1-1.8-3.85"/><path d="M12.8 2.5v3.3H9.5z" fill="currentColor"/>',
    x: '<path class="h" stroke-width="4" d="M4 4l8 8M12 4l-8 8"/><path d="M4 4l8 8M12 4l-8 8"/>',
    check: '<path class="h" stroke-width="4" d="M3.5 8.5l3 3 6-7"/><path d="M3.5 8.5l3 3 6-7"/>',
    plus: '<path class="h" stroke-width="4" d="M8 3v10M3 8h10"/><path d="M8 3v10M3 8h10"/>',
    warn: '<path class="t" d="M7 3.7Q8 2 9 3.7L13.6 11.8Q14.5 13.5 12.6 13.5H3.4Q1.5 13.5 2.4 11.8Z"/><path d="M8 6.3v3.2"/><circle cx="8" cy="11.4" r=".85" fill="currentColor" stroke="none"/>',
    info: '<circle class="t" cx="8" cy="8" r="6.5"/><circle cx="8" cy="4.9" r=".9" fill="currentColor" stroke="none"/><path d="M8 7.3v4.2"/>',
    more: '<circle class="t" stroke="none" cx="8" cy="3.8" r="1.9"/><circle class="t" stroke="none" cx="8" cy="8" r="1.9"/><circle class="t" stroke="none" cx="8" cy="12.2" r="1.9"/><circle cx="8" cy="3.8" r="1" fill="currentColor" stroke="none"/><circle cx="8" cy="8" r="1" fill="currentColor" stroke="none"/><circle cx="8" cy="12.2" r="1" fill="currentColor" stroke="none"/>',
    chev: '<path class="t" d="M3.5 5.5h9L8 11z"/>',
    chevr: '<path class="t" d="M5.5 3.5v9L11 8z"/>',
    chevu: '<path class="t" d="M3.5 10.5h9L8 5z"/>',
    sort: '<path d="M8 2.5l3.5 4h-7z" fill="currentColor" stroke="none"/><path class="t" d="M8 13.5l-3.5-4h7z"/>',
    play: '<path class="t" d="M4.5 3v10l8.5-5z"/>',
    pause: '<rect class="t" x="4" y="3" width="3" height="10" rx="1"/><rect class="t" x="9" y="3" width="3" height="10" rx="1"/>',
    open: '<rect class="t" x="1.5" y="2.5" width="13" height="11" rx="1.5"/><path d="M6 10.5l4-4M7 6.5h3v3"/>',
    speaker: '<path class="t" d="M2.5 5.5h2L8 2.5v11l-3.5-3h-2a1 1 0 0 1-1-1v-3a1 1 0 0 1 1-1z"/><path d="M9.5 6a3 3 0 0 1 0 4M11 4.5a5 5 0 0 1 0 7"/>',
    muted: '<path class="t" d="M2.5 5.5h2L8 2.5v11l-3.5-3h-2a1 1 0 0 1-1-1v-3a1 1 0 0 1 1-1z"/><path d="M10.5 6l4 4M14.5 6l-4 4"/>',
    undo: '<rect class="t" x="2.5" y="11" width="11" height="2.5" rx="1"/><path d="M5.5 3 3 5.5 5.5 8"/><path d="M3 5.5h7a2.5 2.5 0 0 1 2.5 2.5v.5"/>',
    redo: '<rect class="t" x="2.5" y="11" width="11" height="2.5" rx="1"/><path d="M10.5 3 13 5.5 10.5 8"/><path d="M13 5.5H6A2.5 2.5 0 0 0 3.5 8v.5"/>',
    'mark-in': '<path class="t" stroke="none" d="M5 6h8.5a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H5z"/><rect x="1.5" y="6" width="13" height="4" rx="1"/><path d="M6.5 3H5v10h1.5"/>',
    'mark-out': '<path class="t" stroke="none" d="M11 6H2.5a1 1 0 0 0-1 1v2a1 1 0 0 0 1 1H11z"/><rect x="1.5" y="6" width="13" height="4" rx="1"/><path d="M9.5 3H11v10H9.5"/>',
    crop: '<rect class="t" stroke="none" x="4.5" y="4.5" width="7" height="7"/><path d="M4.5 1.5v10h10"/><path d="M1.5 4.5h10v10"/>',
  } as const

  export type IconName = keyof typeof PATHS

  /// The icons of the controls are drawn 50 % larger than the size their
  /// callers ask (12 → 18, 14 → 21, 16 → 24). The large ones (illustrations
  /// of empty pages, game tiles) and the tiny ones (in an 11 px status dot)
  /// keep their size.
  export const SCALE = 1.5
  export function shown(size: number): number {
    return size >= 12 && size <= 16 ? Math.round(size * SCALE) : size
  }
</script>

<script lang="ts">
  let { name, size = 16, weight = 1.4 }: { name: IconName; size?: number; weight?: number } = $props()

  const px = $derived(shown(size))
  // The stroke is in units of the 16 grid: scaled with the icon it would
  // thicken. Brought back so the line keeps about the weight it had.
  const stroke = $derived(px === size ? weight : weight / Math.sqrt(px / size))
</script>

<svg
  class="ic"
  width={px}
  height={px}
  viewBox="0 0 16 16"
  fill="none"
  stroke="currentColor"
  stroke-width={stroke}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true">{@html PATHS[name]}</svg>

<style>
  .ic {
    display: inline-block;
    flex: none;
    vertical-align: middle;
  }

  /* The tint, from the theme. At rest it is off (--tint-o: 0): the icons
     are one colour. The drawings come through {@html}, hence :global. */
  .ic :global(.t) {
    fill: var(--tint, currentColor);
    fill-opacity: var(--tint-o, 0);
  }

  .ic :global(.h) {
    stroke: var(--tint, currentColor);
    stroke-opacity: var(--tint-o, 0);
  }

  /* In a selected control (the current page, a pressed toggle, the chosen
     option), the icon turns duotone. */
  :global(:is([aria-current='page'], [aria-pressed='true'], [aria-checked='true'], .on)) .ic {
    --tint-o: var(--tint-o-on, 0.35);
  }
</style>
