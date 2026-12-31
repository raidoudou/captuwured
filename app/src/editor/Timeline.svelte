<script lang="ts">
  import { t } from '../lib/i18n.svelte'
  import type { EditState, FrameKey } from '../lib/types'
  import { NEAR_MS } from './moves'
  import { pieceAt, pieces, speedOf, speedText } from './edit'
  import { formatClock, gaps, rulerTicks, type Ranges } from './timeline'
  import { panBy, WHEEL_STEP, whole, zoomBy, zoomOf, type Shown } from './zoom'

  // The timeline (mockup B): the ruler, the filmstrip, the start and end
  // handles, the removed passages hatched, the playhead. A click (or a
  // drag) moves the playhead and selects the piece under it. The parts left
  // out are drawn from `ranges`: the cuts asked for, or in fast mode the
  // parts the export plan of the core writes (starts moved to keyframes).
  // Moving a handle only shows it; the change is given at the end of the
  // drag (`onstart`, `onend`), the image follows meanwhile (`onseek`).
  // Zoomed, it draws the part `shown` of the clip: Ctrl+wheel zooms where
  // the pointer is, the wheel (or the bar at the foot) moves along.
  let {
    duration,
    shown = whole(duration),
    onshown,
    edit,
    ranges,
    filmstrip,
    position,
    selected,
    keys = [],
    onkeyremove,
    onseek,
    onselect,
    onstart,
    onend,
  }: {
    duration: number
    /// The part of the clip drawn (the whole clip without it).
    shown?: Shown
    onshown?: (shown: Shown) => void
    edit: EditState
    ranges: Ranges
    filmstrip: string
    position: number
    selected: number | null
    /// The positions of a vertical frame that moves: a click goes to one,
    /// Delete removes it.
    keys?: readonly FrameKey[]
    onkeyremove?: (at_ms: number) => void
    onseek: (ms: number) => void
    onselect: (piece: number | null) => void
    /// Moves the start (or the end); gives where it is now (the model may
    /// keep another value, or refuse). `merge`: steps of the same key make
    /// one change.
    onstart: (ms: number, merge?: string) => number
    onend: (ms: number, merge?: string) => number
  } = $props()

  /// Arrow keys on a handle: 0,1 s, 1 s with Shift.
  const STEP_MS = 100
  const BIG_STEP_MS = 1000

  let strip: HTMLDivElement
  let width = $state(0)
  let filmstripBroken = $state(false)
  /// The handle or the playhead being dragged, and where it is.
  let drag = $state<{ what: 'start' | 'end' | 'head'; ms: number } | null>(null)

  let start = $derived(drag?.what === 'start' ? drag.ms : edit.start_ms)
  let end = $derived(drag?.what === 'end' ? drag.ms : edit.end_ms)
  let list = $derived(pieces(edit))
  let ticks = $derived(rulerTicks(duration, Math.max(2, Math.floor(width / 90)), shown.from, shown.to))
  let span = $derived(Math.max(1, shown.to - shown.from))
  let zoomed = $derived(zoomOf(shown, duration) > 1)
  /// What the copy leaves out: outside the start and end (dimmed), or a
  /// passage removed (hatched).
  let zones = $derived.by(() => {
    const out: { from: number; to: number; kind: 'out' | 'cut' }[] = []
    const kept = drag && drag.what !== 'head' ? previewRanges(ranges, start, end) : ranges
    for (const [from, to] of gaps(kept, duration)) {
      const parts: [number, number, 'out' | 'cut'][] = [
        [from, Math.min(to, start), 'out'],
        [Math.max(from, start), Math.min(to, end), 'cut'],
        [Math.max(from, end), to, 'out'],
      ]
      for (const [a, b, kind] of parts) if (b > a) out.push({ from: a, to: b, kind })
    }
    return out
  })

  /// The kept parts while a handle moves, before the change is made.
  function previewRanges(r: Ranges, from: number, to: number): [number, number][] {
    return r.map(([a, b]): [number, number] => [Math.max(a, from), Math.min(b, to)]).filter(([a, b]) => b > a)
  }

  /// Where `ms` is, and how wide `ms` are, in the part shown.
  const pct = (ms: number) => `${((ms - shown.from) / span) * 100}%`
  const wide = (ms: number) => `${(ms / span) * 100}%`

  /// The position under the pointer: past the edges too (a drag goes on
  /// there, the part shown follows it), but inside the clip.
  function msAt(event: MouseEvent): number {
    const rect = strip.getBoundingClientRect()
    if (rect.width <= 0) return 0
    const ms = shown.from + ((event.clientX - rect.left) / rect.width) * span
    return Math.round(Math.min(duration, Math.max(0, ms)))
  }

  /// Brings the edge the drag went past to `ms`.
  function follow(ms: number): void {
    if (ms < shown.from) onshown?.(panBy(shown, duration, ms - shown.from))
    else if (ms > shown.to) onshown?.(panBy(shown, duration, ms - shown.to))
  }

  function wheel(event: WheelEvent): void {
    if (!onshown || drag) return
    if (event.ctrlKey) {
      event.preventDefault()
      if (event.deltaY) onshown(zoomBy(shown, duration, event.deltaY < 0 ? WHEEL_STEP : 1 / WHEEL_STEP, msAt(event)))
    } else if (zoomed) {
      event.preventDefault()
      const delta = Math.abs(event.deltaX) > Math.abs(event.deltaY) ? event.deltaX : event.deltaY
      onshown(panBy(shown, duration, (delta / Math.max(1, width)) * span))
    }
  }

  /// `wheel` cancels the event: Svelte's own `onwheel` is passive.
  function wheeled(node: HTMLElement) {
    node.addEventListener('wheel', wheel, { passive: false })
    return { destroy: () => node.removeEventListener('wheel', wheel) }
  }

  /// The bar at the foot, dragged: where it was taken.
  let bar: { x: number; from: number } | null = null

  function barDown(event: PointerEvent & { currentTarget: HTMLElement }): void {
    if (event.button !== 0) return
    event.preventDefault()
    event.currentTarget.setPointerCapture(event.pointerId)
    // Beside the thumb: it comes under the pointer.
    const at = msAt0(event)
    if (at < shown.from || at > shown.to) onshown?.(panBy(shown, duration, at - (shown.from + shown.to) / 2))
    bar = { x: event.clientX, from: shown.from }
  }

  /// The position under the pointer on the bar (the whole clip).
  function msAt0(event: MouseEvent): number {
    const rect = strip.getBoundingClientRect()
    return rect.width > 0 ? ((event.clientX - rect.left) / rect.width) * duration : 0
  }

  function barMove(event: PointerEvent): void {
    if (!bar || width <= 0) return
    onshown?.(panBy(shown, duration, bar.from + ((event.clientX - bar.x) / width) * duration - shown.from))
  }

  function grab(event: PointerEvent, what: 'start' | 'end' | 'head'): void {
    if (event.button !== 0) return
    event.preventDefault()
    event.stopPropagation()
    strip.setPointerCapture(event.pointerId)
    const ms = msAt(event)
    if (what === 'head') {
      drag = { what, ms }
      onselect(pieceAt(edit, ms))
      onseek(ms)
    } else {
      drag = { what, ms: what === 'start' ? edit.start_ms : edit.end_ms }
    }
  }

  function move(event: PointerEvent): void {
    if (!drag) return
    let ms = msAt(event)
    if (drag.what === 'start') ms = Math.min(ms, edit.end_ms - 100)
    if (drag.what === 'end') ms = Math.max(ms, edit.start_ms + 100)
    drag = { ...drag, ms }
    follow(ms)
    onseek(ms)
  }

  function release(): void {
    const done = drag
    drag = null
    if (done?.what === 'start' && done.ms !== edit.start_ms) onstart(done.ms)
    if (done?.what === 'end' && done.ms !== edit.end_ms) onend(done.ms)
  }

  function handleKey(event: KeyboardEvent, what: 'start' | 'end'): void {
    const step = event.shiftKey ? BIG_STEP_MS : STEP_MS
    const now = what === 'start' ? edit.start_ms : edit.end_ms
    const to: Record<string, number> = {
      ArrowLeft: now - step,
      ArrowDown: now - step,
      ArrowRight: now + step,
      ArrowUp: now + step,
      Home: 0,
      End: duration,
    }
    if (!(event.key in to)) return
    event.preventDefault()
    const ms = Math.min(duration, Math.max(0, to[event.key]))
    // The image goes where the handle is, not where it was asked to go.
    onseek(what === 'start' ? onstart(ms, 'start') : onend(ms, 'end'))
  }
</script>

<div class="tl" data-part="timeline" use:wheeled>
  <div class="ruler" data-part="timeline-ruler" aria-hidden="true">
    {#each ticks as tick (tick)}
      <span
        class="tick"
        data-part="timeline-tick"
        class:first={tick === 0}
        class:last={tick === duration}
        style:left={pct(tick)}>{formatClock(tick).replace(/\.0$/, '')}</span
      >
    {/each}
  </div>
  <div
    class="strip"
    data-part="timeline-strip"
    bind:this={strip}
    bind:clientWidth={width}
    onpointerdown={(e) => grab(e, 'head')}
    onpointermove={move}
    onpointerup={release}
    onpointercancel={release}
    role="presentation"
  >
    {#if !filmstripBroken}
      <img class="film" data-part="timeline-filmstrip" src={filmstrip} alt="" draggable="false" style:left={pct(0)} style:width={wide(duration)} onerror={() => (filmstripBroken = true)} />
    {/if}
    {#each zones as zone (zone.from)}
      <div class="zone {zone.kind}" data-part="timeline-zone" style:left={pct(zone.from)} style:width={wide(zone.to - zone.from)}></div>
    {/each}
    {#each list as piece, i (piece.from)}
      {@const speed = speedOf(edit, piece.from)}
      {@const name = piece.removed
        ? t('editor.timeline.piece_removed', { from: formatClock(piece.from), to: formatClock(piece.to) })
        : t('editor.timeline.piece', { from: formatClock(piece.from), to: formatClock(piece.to) })}
      <button
        class="piece"
        data-part="timeline-piece"
        class:on={selected === i}
        style:left={pct(piece.from)}
        style:width={wide(piece.to - piece.from)}
        aria-pressed={selected === i}
        aria-label={speed === 1 ? name : t('editor.timeline.piece_speed', { piece: name, speed: speedText(speed) })}
        onpointerdown={(e) => e.button === 0 && grab(e, 'head')}
        onclick={(e) => {
          // A pointer already selected it (`grab`); the keyboard comes here.
          if (e.detail === 0) {
            onselect(i)
            onseek(piece.from)
          }
        }}
      >
        {#if speed !== 1 && !piece.removed}<span class="speed" data-part="timeline-piece-speed" aria-hidden="true">{speedText(speed)}</span>{/if}
      </button>
    {/each}
    {#each keys as key (key.at_ms)}
      <button
        class="key"
        data-part="timeline-key"
        class:on={Math.abs(key.at_ms - position) <= NEAR_MS}
        style:left={pct(key.at_ms)}
        aria-label={t('editor.moves.key', { at: formatClock(key.at_ms) })}
        title={t('editor.moves.key_hint')}
        onpointerdown={(e) => e.stopPropagation()}
        onclick={() => onseek(key.at_ms)}
        onkeydown={(e) => {
          if (e.key !== 'Delete') return
          e.preventDefault()
          e.stopPropagation()
          onkeyremove?.(key.at_ms)
        }}
      ></button>
    {/each}
    <div
      class="handle start"
      data-part="timeline-start-handle"
      style:left={pct(start)}
      role="slider"
      tabindex="0"
      aria-label={t('editor.timeline.start')}
      aria-valuemin={0}
      aria-valuemax={duration}
      aria-valuenow={start}
      aria-valuetext={formatClock(start)}
      onpointerdown={(e) => grab(e, 'start')}
      onkeydown={(e) => handleKey(e, 'start')}
    ></div>
    <div
      class="handle end"
      data-part="timeline-end-handle"
      style:left={pct(end)}
      role="slider"
      tabindex="0"
      aria-label={t('editor.timeline.end')}
      aria-valuemin={0}
      aria-valuemax={duration}
      aria-valuenow={end}
      aria-valuetext={formatClock(end)}
      onpointerdown={(e) => grab(e, 'end')}
      onkeydown={(e) => handleKey(e, 'end')}
    ></div>
    <div class="head" data-part="playhead" style:left={pct(drag?.what === 'head' ? drag.ms : position)} aria-hidden="true"></div>
  </div>
  <!-- The wheel and the keys do the same: nothing to say to a reader. -->
  <div
    class="bar"
    data-part="timeline-scroll"
    class:zoomed
    aria-hidden="true"
    onpointerdown={barDown}
    onpointermove={barMove}
    onpointerup={() => (bar = null)}
    onpointercancel={() => (bar = null)}
  >
    <div class="thumb" data-part="timeline-scroll-thumb" style:left="{(shown.from / duration) * 100}%" style:width="{(span / duration) * 100}%"></div>
  </div>
</div>

<style>
  /* The positions the script sets (ticks, zones, pieces, handles, playhead)
     and the drag surface. */
  @layer base {
    .tl {
      position: relative !important;
      user-select: none !important;
      /* What is outside the part shown is cut, with room for the handles
         at the very ends. */
      overflow-x: clip !important;
      margin: 0 -6px !important;
      padding: 0 6px !important;
    }

    .bar {
      position: relative !important;
      touch-action: none !important;
    }

    .bar:not(.zoomed) {
      visibility: hidden !important;
    }

    .thumb {
      position: absolute !important;
      top: 0 !important;
      bottom: 0 !important;
    }

    .ruler {
      position: relative !important;
    }

    .tick {
      position: absolute !important;
    }

    .strip {
      position: relative !important;
      touch-action: none !important;
    }

    .film {
      position: absolute !important;
      top: 0 !important;
      bottom: 0 !important;
      max-width: none !important;
      pointer-events: none !important;
    }

    .zone {
      position: absolute !important;
      top: 0 !important;
      bottom: 0 !important;
      pointer-events: none !important;
    }

    .piece {
      position: absolute !important;
      top: 0 !important;
      bottom: 0 !important;
    }

    .speed {
      pointer-events: none !important;
    }

    .handle,
    .key {
      position: absolute !important;
    }

    .head {
      position: absolute !important;
      pointer-events: none !important;
    }
  }

  @layer windows11 {
    .tl {
      min-width: 0;
    }

    .ruler {
      height: 16px;
      margin-bottom: 3px;
      font-size: 10.5px;
      color: var(--dim);
    }

    .tick {
      top: 0;
      transform: translateX(-50%);
      white-space: nowrap;
    }

    .tick.first {
      transform: none;
    }

    .tick.last {
      transform: translateX(-100%);
    }

    .strip {
      height: 42px;
      border-radius: 5px;
      background: var(--stage);
      cursor: pointer;
    }

    .bar {
      height: 6px;
      margin-top: 7px;
      border-radius: 3px;
      background: var(--sub);
    }

    .thumb {
      min-width: 12px;
      border-radius: 3px;
      background: var(--dim);
    }

    .bar:hover .thumb {
      background: var(--mut);
    }

    .film {
      height: 100%;
      border-radius: 5px;
      object-fit: fill;
    }

    .zone.out {
      background: var(--scrim);
    }

    .zone.cut {
      background: repeating-linear-gradient(
        135deg,
        color-mix(in srgb, var(--danger) 60%, transparent) 0 6px,
        var(--scrim) 6px 12px
      );
      border-left: 2px solid var(--danger);
      border-right: 2px solid var(--danger);
    }

    .piece {
      border-radius: 3px;
    }

    .piece:hover,
    .piece:focus-visible {
      background: var(--hover);
    }

    /* The speed of a piece played faster or slower, at its top left. */
    .speed {
      position: absolute;
      left: 4px;
      top: 3px;
      padding: 0 5px;
      border-radius: 3px;
      background: var(--scrim);
      color: var(--on-scrim);
      font-size: 11px;
      line-height: 16px;
      font-weight: 600;
    }

    .piece.on {
      box-shadow: inset 0 0 0 2px var(--acc);
    }

    .piece:focus-visible {
      outline-offset: -2px;
    }

    /* A position of the vertical frame: a diamond at the foot. */
    .key {
      bottom: -5px;
      width: 12px;
      height: 12px;
      margin-left: -6px;
      transform: rotate(45deg);
      border: 2px solid var(--stage);
      border-radius: 3px;
      background: var(--on-stage);
      z-index: 4;
    }

    .key:hover,
    .key.on {
      background: var(--acc);
    }

    .key:focus-visible {
      outline: 2px solid var(--acc);
      outline-offset: 1px;
    }

    .handle {
      top: -4px;
      bottom: -4px;
      width: 10px;
      border-radius: var(--radius-ctl);
      background: var(--acc);
      cursor: ew-resize;
      z-index: 2;
    }

    .handle.start {
      transform: translateX(-5px);
    }

    .handle.end {
      transform: translateX(-5px);
    }

    .handle::after {
      content: '';
      position: absolute;
      left: 4px;
      top: 14px;
      bottom: 14px;
      width: 2px;
      border-radius: 1px;
      background: var(--on-acc);
    }

    .handle:focus-visible {
      outline-offset: 2px;
    }

    .head {
      top: -16px;
      bottom: -6px;
      width: 2px;
      margin-left: -1px;
      background: var(--on-stage);
      box-shadow: 0 0 0 1px var(--stage);
      z-index: 3;
    }

    .head::before {
      content: '';
      position: absolute;
      top: 0;
      left: -5px;
      border: 6px solid transparent;
      border-top: 8px solid var(--tx);
    }
  }
</style>
