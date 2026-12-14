<script lang="ts" module>
  // The line icons of the mockup (16 × 16, stroke of the text color).
  const PATHS = {
    clip: '<rect x="1.5" y="3.5" width="13" height="9" rx="1.5"/><path d="M6.5 6.2v3.6L9.8 8z" fill="currentColor" stroke="none"/>',
    cam: '<path d="M2 5.5h2.6L6 3.5h4l1.4 2H14v7H2z"/><circle cx="8" cy="8.8" r="2.1"/>',
    folder: '<path d="M1.5 3.5h4.5l1.5 1.5h7v7.5h-13z"/>',
    gear: '<circle cx="8" cy="8" r="2.2"/><path d="M8 1.5v2M8 12.5v2M1.5 8h2M12.5 8h2M3.4 3.4l1.4 1.4M11.2 11.2l1.4 1.4M3.4 12.6l1.4-1.4M11.2 4.8l1.4-1.4"/>',
    x: '<path d="M3.5 3.5l9 9M12.5 3.5l-9 9"/>',
    rename: '<path d="M9.5 2.5l3.5 3.5-6.8 6.8H2.7V9.3z"/><path d="M8.2 3.8l3.5 3.5"/>',
    trash: '<path d="M2.5 4h11M6 4V2.5h4V4M4 4l.7 9.5h6.6L12 4"/>',
    search: '<circle cx="7" cy="7" r="4.5"/><path d="M10.4 10.4L14 14"/>',
    more: '<circle cx="3.5" cy="8" r=".9" fill="currentColor"/><circle cx="8" cy="8" r=".9" fill="currentColor"/><circle cx="12.5" cy="8" r=".9" fill="currentColor"/>',
    chev: '<path d="M4 6l4 4 4-4"/>',
    chevr: '<path d="M6 4l4 4-4 4"/>',
    chevu: '<path d="M4 10l4-4 4 4"/>',
    lib: '<rect x="1.5" y="2" width="5.5" height="5" rx="1"/><rect x="9" y="2" width="5.5" height="5" rx="1"/><rect x="1.5" y="9" width="5.5" height="5" rx="1"/><rect x="9" y="9" width="5.5" height="5" rx="1"/>',
    check: '<path d="M3.5 8.5l3 3 6-7"/>',
    tiles: '<rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><circle cx="5.5" cy="6.5" r="1.2"/><path d="M14.5 11l-4-3.5-6.5 6"/>',
    list: '<rect x="1.5" y="3" width="3" height="3" rx=".6"/><rect x="1.5" y="10" width="3" height="3" rx=".6"/><path d="M7 4.5h7.5M7 11.5h7.5"/>',
    details: '<path d="M1.5 3.5h13M1.5 8h13M1.5 12.5h13M5.5 2v12"/>',
    warn: '<path d="M8 2l6.5 11.5h-13z"/><path d="M8 6.5v3.2M8 11.6v.1"/>',
    info: '<circle cx="8" cy="8" r="6.5"/><path d="M8 7.2v4M8 4.8v.1"/>',
    sort: '<path d="M5 2.5v11M2.5 11l2.5 2.5L7.5 11M11 13.5v-11M8.5 5L11 2.5 13.5 5"/>',
    open: '<path d="M3.5 3l9 5-9 5z"/>',
    home: '<path d="M2.5 7L8 2.5 13.5 7v6.5h-11z"/>',
    kbd: '<rect x="1.5" y="4" width="13" height="8" rx="1.2"/><path d="M4 6.5h.1M6.5 6.5h.1M9 6.5h.1M11.5 6.5h.1M5 9.5h6"/>',
    vid: '<rect x="1.5" y="3.5" width="9.5" height="9" rx="1.2"/><path d="M11 7l3.5-2v6L11 9"/>',
    game: '<path d="M4.5 4.5h7a3 3 0 0 1 3 3.2l-.4 3.2a1.6 1.6 0 0 1-2.8.8L9.8 10H6.2l-1.5 1.7a1.6 1.6 0 0 1-2.8-.8l-.4-3.2a3 3 0 0 1 3-3.2z"/><path d="M5 6.6v2M4 7.6h2M10.6 7.6h.1M12 7.6h.1"/>',
    plus: '<path d="M8 3v10M3 8h10"/>',
    speaker: '<path d="M2 6h3l4-3v10l-4-3H2z"/><path d="M11.5 5.5a3.5 3.5 0 0 1 0 5"/>',
    muted: '<path d="M2 6h3l4-3v10l-4-3H2z"/><path d="M11 6l4 4M15 6l-4 4"/>',
    scissors: '<circle cx="4" cy="4.5" r="2"/><circle cx="4" cy="11.5" r="2"/><path d="M5.7 5.6L14 12M5.7 10.4L14 4"/>',
    play: '<path d="M5 3.2v9.6L12.8 8z" fill="currentColor"/>',
    pause: '<path d="M5 3.5v9M11 3.5v9" stroke-width="2.2"/>',
    undo: '<path d="M5.5 3.5L2.5 6.5l3 3"/><path d="M2.5 6.5h7a4 4 0 0 1 0 8H7"/>',
    redo: '<path d="M10.5 3.5l3 3-3 3"/><path d="M13.5 6.5h-7a4 4 0 0 0 0 8H9"/>',
    'mark-in': '<path d="M6 2.5H3.5v11H6"/><path d="M8 8h5.5M11 5.5L13.5 8 11 10.5"/>',
    'mark-out': '<path d="M10 2.5h2.5v11H10"/><path d="M2.5 8H8M5.5 5.5L8 8l-2.5 2.5"/>',
    crop: '<path d="M4.5 1.5v10h10"/><path d="M1.5 4.5h10v10"/>',
    share: '<path d="M8 10V2.5M5 5.5l3-3 3 3"/><path d="M2.5 9.5v4h11v-4"/>',
    cloud: '<path d="M4.5 12.5h7.2a2.8 2.8 0 0 0 .3-5.6A4 4 0 0 0 4.3 7a2.8 2.8 0 0 0 .2 5.5z"/>',
    copy: '<rect x="5.5" y="5.5" width="8" height="8" rx="1.2"/><path d="M10.5 5.5v-2a1 1 0 0 0-1-1h-6a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2"/>',
    link: '<path d="M6.8 9.2l2.4-2.4"/><path d="M7.5 4.5l1.2-1.2a2.6 2.6 0 0 1 3.7 3.7l-1.2 1.2M8.5 11.5l-1.2 1.2a2.6 2.6 0 0 1-3.7-3.7l1.2-1.2"/>',
    retry: '<path d="M13 8a5 5 0 1 1-1.5-3.6"/><path d="M11.8 1.8v2.9H8.9"/>',
  } as const

  export type IconName = keyof typeof PATHS
</script>

<script lang="ts">
  let { name, size = 16, weight = 1.4 }: { name: IconName; size?: number; weight?: number } = $props()
</script>

<svg
  class="ic"
  width={size}
  height={size}
  viewBox="0 0 16 16"
  fill="none"
  stroke="currentColor"
  stroke-width={weight}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true">{@html PATHS[name]}</svg>

<style>
  .ic {
    display: inline-block;
    flex: none;
    vertical-align: middle;
  }
</style>
