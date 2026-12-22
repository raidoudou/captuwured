<script lang="ts">
  import { t } from '../lib/i18n.svelte'
  import type { EditState, FrameKey } from '../lib/types'
  import { NEAR_MS } from './moves'
  import { pieceAt, pieces, speedOf, speedText } from './edit'
  import { formatClock, gaps, msToX, rulerTicks, xToMs, type Ranges } from './timeline'

  // The timeline (mockup B): the ruler, the filmstrip, the start and end
  // handles, the removed passages hatched, the playhead. A click (or a
  // drag) moves the playhead and selects the piece under it. The parts left
  // out are drawn from `ranges`: the cuts asked for, or in fast mode the
  // parts the export plan of the core writes (starts moved to keyframes).
  // Moving a handle only shows it; the change is given at the end of the
  // drag (`onstart`, `onend`), the image follows meanwhile (`onseek`).
  let {
    duration,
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
  let ticks = $derived(rulerTicks(duration, Math.max(2, Math.floor(width / 90))))
  /// What the copy leaves out: outside the start and end (dimmed), or a
  /// passage removed (hatched).
  let zones = $derived.by(() => {
    const out: { from: number; to: number; kind: 'out' | 'cut' }[] = []
    const shown = drag && drag.what !== 'head' ? previewRanges(ranges, start, end) : ranges
    for (const [from, to] of gaps(shown, duration)) {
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

  const pct = (ms: number) => `${msToX(ms, 100, duration)}%`

  function msAt(event: PointerEvent): number {
    const rect = strip.getBoundingClientRect()
    return xToMs(event.clientX - rect.left, rect.width, duration)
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

<div class="tl" data-part="timeline">
  <div class="ruler" data-part="timeline-ruler" aria-hidden="true">
    {#each ticks as tick (tick)}
      <span
        class="tick"
        data-part="timeline-tick"
        class:first={tick === 0}
        class:last={tick === duration}
        style:left={pct(tick)}>{formatClock(tick).replace(/\.\d$/, '')}</span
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
      <img class="film" data-part="timeline-filmstrip" src={filmstrip} alt="" draggable="false" onerror={() => (filmstripBroken = true)} />
    {/if}
    {#each zones as zone (zone.from)}
      <div class="zone {zone.kind}" data-part="timeline-zone" style:left={pct(zone.from)} style:width={pct(zone.to - zone.from)}></div>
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
        style:width={pct(piece.to - piece.from)}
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
</div>

<style>
  /* The positions the script sets (ticks, zones, pieces, handles, playhead)
     and the drag surface. */
  @layer base {
    .tl {
      position: relative !important;
      user-select: none !important;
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
      inset: 0 !important;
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

    .film {
      width: 100%;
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
