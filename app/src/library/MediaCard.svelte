<script lang="ts" module>
  /// The year left out of the dates of the cards.
  const THIS_YEAR = new Date().getFullYear()
  /// Waits before asking a thumbnail again (see `ThumbRetry`).
  const RETRY_MS = [2000, 6000]
</script>

<script lang="ts">
  import Icon from '../lib/Icon.svelte'
  import { thumbUrl } from '../lib/api'
  import { formatBytes, formatDuration, formatResolution, formatTakenAt, stem } from '../lib/format'
  import type { MediaItem } from '../lib/types'
  import { nearScreen } from './nearScreen'
  import type { Badge } from './share'
  import { ThumbRetry } from './thumbRetry'

  // A card of the grid (mockup B): thumbnail with the duration (or PNG)
  // and the badge of its share (« Partagé », « Envoi… », « Échec »), name,
  // date and size. On hover: the box to
  // select it and the « … » button of its menu (mouse only: the keyboard
  // has Space and the menu key). The whole card is one button, the one
  // focus stop of the grid when `tabbable` (roving tabindex).
  let {
    item,
    badge,
    selected,
    tabbable,
    onpick,
    ontoggle,
    onopen,
    onmenu,
    onkey,
  }: {
    item: MediaItem
    /// Its share (`badgeFor`), if any.
    badge: Badge | null
    selected: boolean
    tabbable: boolean
    /// A click on the card, with its modifiers (Ctrl, Maj).
    onpick: (event: MouseEvent) => void
    /// The box: adds or takes it out of the selection.
    ontoggle: () => void
    onopen: () => void
    /// Its menu, at a point of the window.
    onmenu: (x: number, y: number) => void
    /// A key on the card (moves, Space, Enter, menu key…).
    onkey: (event: KeyboardEvent) => void
  } = $props()

  /// The card has come near the screen once: its thumbnail is asked for.
  let near = $state(false)
  /// Version of the URL: a retry asks again under a new one.
  let attempt = $state(0)
  /// Failures of this version of the file (`mtime_ms`) since the last time
  /// the card came near the screen.
  const retry = new ThumbRetry(RETRY_MS)
  let timer: ReturnType<typeof setTimeout> | undefined
  /// The thumbnail of this `mtime_ms` could not be had: the icon of the
  /// type instead (a new file, a new try).
  let failedFor = $state<number | null>(null)
  let failed = $derived(failedFor === item.mtime_ms)

  let date = $derived(formatTakenAt(item.taken_at))
  let tooltip = $derived(
    [item.name, date, item.width && item.height ? formatResolution(item.width, item.height) : null]
      .filter(Boolean)
      .join(' · '),
  )
  let source = $derived(thumbUrl(item) + (attempt ? `?r=${attempt}` : ''))

  function nearChanged(isNear: boolean) {
    if (!isNear) return
    near = true
    if (failed) {
      // Back near the screen after a failure: one more round.
      failedFor = null
      retry.reset()
      attempt++
    }
  }

  function thumbFailed() {
    clearTimeout(timer)
    const wait = retry.failed(item.mtime_ms)
    if (wait === null) failedFor = item.mtime_ms
    else timer = setTimeout(() => attempt++, wait)
  }

  $effect(() => () => clearTimeout(timer))

  function keydown(event: KeyboardEvent) {
    if (event.key === 'Enter') {
      event.preventDefault()
      onopen()
    } else if (event.key === ' ') {
      event.preventDefault()
      ontoggle()
    } else if (event.key === 'ContextMenu' || (event.key === 'F10' && event.shiftKey)) {
      event.preventDefault()
      const box = (event.currentTarget as HTMLElement).getBoundingClientRect()
      onmenu(box.left + box.width / 2, box.top + 30)
    } else {
      onkey(event)
    }
  }

  function more(event: MouseEvent) {
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect()
    onmenu(box.left, box.bottom + 4)
  }
</script>

<div class="card" class:sel={selected} data-id={item.id} title={tooltip} use:nearScreen={nearChanged}>
  <button
    class="hit"
    tabindex={tabbable ? 0 : -1}
    aria-pressed={selected}
    aria-label="{stem(item.name)}, {date}"
    onclick={onpick}
    ondblclick={onopen}
    oncontextmenu={(e) => {
      e.preventDefault()
      onmenu(e.clientX, e.clientY)
    }}
    onkeydown={keydown}
  ></button>
  <div class="th">
    {#if failed}
      <span class="fallback"><Icon name={item.kind === 'clip' ? 'clip' : 'cam'} size={28} weight={1.2} /></span>
    {:else if near}
      <img src={source} alt="" loading="lazy" decoding="async" draggable="false" onerror={thumbFailed} />
    {/if}
    {#if badge}
      <span class="badge {badge.tone}">
        {#if badge.tone === 'ok'}<Icon name="check" size={12} weight={1.8} />{:else if badge.tone === 'ko'}<Icon
            name="warn"
            size={12}
            weight={1.8}
          />{/if}{badge.label}
        {#if badge.tone === 'up'}<i class="bar"><i style:width="{Math.round((badge.progress ?? 0) * 100)}%"></i></i>{/if}
      </span>
    {/if}
    <span class="pill">{item.kind === 'clip' && item.duration_ms !== null ? formatDuration(item.duration_ms) : item.kind === 'clip' ? 'MP4' : 'PNG'}</span>
    <button
      class="ck"
      tabindex="-1"
      aria-label={selected ? 'Retirer de la sélection' : 'Ajouter à la sélection'}
      onclick={ontoggle}
      ondblclick={(e) => e.stopPropagation()}>{#if selected}<Icon name="check" size={14} weight={2} />{/if}</button
    >
    <button class="more" tabindex="-1" aria-label="Actions" onclick={more} ondblclick={(e) => e.stopPropagation()}><Icon name="more" /></button>
  </div>
  <div class="tx">
    <div class="n">{stem(item.name)}</div>
    <div class="m"><span>{formatTakenAt(item.taken_at, THIS_YEAR)}</span><span>{formatBytes(item.bytes)}</span></div>
  </div>
</div>

<style>
  .card {
    position: relative;
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow: var(--shadow);
    cursor: default;
    user-select: none;
    content-visibility: auto;
    contain-intrinsic-size: auto 190px;
    transition: box-shadow 0.12s, background-color 0.12s;
  }

  .card:hover,
  .card:has(.hit:focus-visible) {
    background: var(--sub);
    box-shadow: var(--shadow-hover);
  }

  .card.sel {
    background: var(--acc-bg);
    border-color: var(--acc);
    box-shadow: 0 0 0 1px var(--acc);
  }

  /* The whole card is the button; the box and « … » sit above it. */
  .hit {
    position: absolute;
    inset: 0;
    z-index: 1;
    border-radius: 8px;
    cursor: default;
  }

  .hit:focus-visible {
    outline: 2px solid var(--acc);
    outline-offset: 2px;
  }

  .th {
    position: relative;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    border-radius: 7px 7px 0 0;
    background: var(--sub);
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .fallback {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--dim);
  }

  .pill {
    position: absolute;
    right: 6px;
    bottom: 6px;
    background: var(--scrim);
    color: var(--on-scrim);
    font-size: 11.5px;
    font-weight: 600;
    padding: 1px 6px;
    border-radius: 4px;
  }

  .badge {
    position: absolute;
    left: 6px;
    top: 6px;
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 11.5px;
    font-weight: 600;
    padding: 2px 7px;
    border-radius: 10px;
  }

  .badge.ok {
    background: var(--ok-bg);
    color: var(--ok);
  }

  .badge.ko {
    background: var(--danger-bg);
    color: var(--danger);
  }

  .badge.up {
    background: var(--scrim);
    color: var(--on-scrim);
  }

  .bar {
    display: block;
    width: 34px;
    height: 4px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--on-scrim) 25%, transparent);
    overflow: hidden;
  }

  .bar i {
    display: block;
    height: 100%;
    background: var(--acc);
  }

  .ck,
  .more {
    position: absolute;
    z-index: 2;
    top: 6px;
    display: none;
    place-items: center;
    background: var(--card);
    color: var(--tx);
  }

  .ck {
    left: 6px;
    width: 20px;
    height: 20px;
    border-radius: 4px;
    border: 1px solid var(--mut);
  }

  .more {
    right: 6px;
    width: 28px;
    height: 28px;
    border-radius: 5px;
    box-shadow: var(--shadow-hover);
  }

  .card:hover .ck,
  .card:has(.hit:focus-visible) .ck,
  .card.sel .ck,
  .card:hover .more,
  .card:has(.hit:focus-visible) .more {
    display: grid;
  }

  .card.sel .ck {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-acc);
  }

  /* Selected: beside the box. Under the pointer or the keyboard focus, the
     « … » button may cover it. */
  .card.sel .badge {
    left: 32px;
  }

  .card:hover .badge,
  .card:has(.hit:focus-visible) .badge {
    display: none;
  }

  .tx {
    padding: 8px 10px 9px;
  }

  .n {
    font-weight: 600;
    font-size: 13px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .m {
    color: var(--mut);
    font-size: 12px;
    display: flex;
    justify-content: space-between;
    gap: 8px;
    white-space: nowrap;
  }

  .m span:first-child {
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
