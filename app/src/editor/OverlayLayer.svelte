<script lang="ts">
  import { t } from '../lib/i18n.svelte'
  import type { Overlay } from '../lib/types'
  import { drawOverlay, imageMissing, keyed, overlayBox, placed, sized, type Box, type OverlayEnv } from './overlays'

  // The overlays on the preview, over the output frame (`frame`, CSS pixels
  // in the box of the image): drawn in a canvas by the same code as the
  // layer of the export, and a box over each one to take it. Drag a box to
  // move it, its corner to size it (the centre stays); the arrow keys move
  // it or size it by 1 % of the frame (10 % with Shift), as the crop frame.
  // A move is shown at once and given at release (`onplace`); the steps of
  // an arrow key are merged. Outside the boxes a click reaches the video.
  let {
    frame,
    overlays,
    env,
    selected,
    onselect,
    onplace,
  }: {
    frame: Box
    overlays: Overlay[]
    env: OverlayEnv
    selected: number | null
    onselect: (index: number) => void
    onplace: (index: number, overlay: Overlay, merge?: string) => void
  } = $props()

  let canvas = $state<HTMLCanvasElement>()
  /// The overlay being dragged, as it is now.
  let moving = $state.raw<{ index: number; overlay: Overlay } | null>(null)
  let pull: { index: number; start: Overlay; x: number; y: number; what: 'move' | 'size' } | null = null

  let shown = $derived(overlays.map((o, i) => (moving?.index === i ? moving.overlay : o)))
  /// A context to measure the texts with (the boxes are in CSS pixels).
  const measure = typeof document !== 'undefined' ? document.createElement('canvas').getContext('2d') : null
  let boxes = $derived(measure ? shown.map((o) => overlayBox(measure, o, frame.w, frame.h, env)) : [])

  const name = (o: Overlay) =>
    o.content.kind === 'text'
      ? t('editor.overlay.kind.text', { text: o.content.text })
      : o.content.kind === 'image'
        ? t('editor.overlay.kind.image', { file: o.content.file })
        : t('editor.overlay.kind.game_date')

  // Drawn again at each change, at the pixels of the screen.
  $effect(() => {
    const g = canvas?.getContext('2d')
    if (!canvas || !g) return
    const scale = window.devicePixelRatio || 1
    const width = Math.max(1, Math.round(frame.w * scale))
    const height = Math.max(1, Math.round(frame.h * scale))
    if (canvas.width !== width) canvas.width = width
    if (canvas.height !== height) canvas.height = height
    g.clearRect(0, 0, width, height)
    for (const overlay of shown) drawOverlay(g, overlay, width, height, env)
  })

  function grab(event: PointerEvent, index: number, what: 'move' | 'size'): void {
    if (event.button !== 0) return
    event.preventDefault()
    event.stopPropagation()
    const target = event.currentTarget as HTMLElement
    target.setPointerCapture(event.pointerId)
    target.focus({ preventScroll: true })
    onselect(index)
    pull = { index, start: overlays[index], x: event.clientX, y: event.clientY, what }
    moving = { index, overlay: overlays[index] }
  }

  function drag(event: PointerEvent): void {
    if (!pull || frame.w <= 0 || frame.h <= 0) return
    const dx = (event.clientX - pull.x) / frame.w
    const dy = (event.clientY - pull.y) / frame.h
    const o = pull.start
    // The centre stays: the corner moves by half the change of width.
    const overlay = pull.what === 'move' ? placed(o, o.x + dx, o.y + dy) : sized(o, o.width + 2 * dx)
    moving = { index: pull.index, overlay }
  }

  function drop(): void {
    const done = moving
    const start = pull?.start
    pull = null
    moving = null
    if (done && start && JSON.stringify(done.overlay) !== JSON.stringify(start)) onplace(done.index, done.overlay)
  }

  function key(event: KeyboardEvent, index: number, what: 'move' | 'size'): void {
    const next = keyed(overlays[index], event.key, event.shiftKey, what)
    if (!next) return
    event.preventDefault()
    event.stopPropagation()
    onselect(index)
    onplace(index, next, `overlay-${what}-${index}`)
  }
</script>

<div
  class="ovl"
  data-part="overlay-layer"
  style:left="{frame.x}px"
  style:top="{frame.y}px"
  style:width="{frame.w}px"
  style:height="{frame.h}px"
>
  <canvas bind:this={canvas} data-part="overlay-canvas" aria-hidden="true"></canvas>
  {#each boxes as box, i (i)}
    {@const overlay = shown[i]}
    {@const missing = imageMissing(overlay, env)}
    <div
      class="box"
      data-part="overlay-box"
      class:missing
      class:on={selected === i}
      class:moving={moving?.index === i}
      style:left="{box.x}px"
      style:top="{box.y}px"
      style:width="{box.w}px"
      style:height="{box.h}px"
      role="button"
      tabindex="0"
      aria-pressed={selected === i}
      aria-label={t('editor.overlay.move', { name: name(overlay) })}
      onpointerdown={(e) => grab(e, i, 'move')}
      onpointermove={drag}
      onpointerup={drop}
      onpointercancel={drop}
      onkeydown={(e) => key(e, i, 'move')}
    >
      {#if missing && overlay.content.kind === 'image'}
        <!-- An image that cannot be shown: its place and its name. -->
        <span class="file" data-part="overlay-box-file" aria-hidden="true">{overlay.content.file}</span>
      {/if}
      {#if selected === i}
        <button
          class="grip"
          data-part="overlay-grip"
          aria-label={t('editor.overlay.resize', { name: name(overlay) })}
          onpointerdown={(e) => grab(e, i, 'size')}
          onpointermove={drag}
          onpointerup={drop}
          onpointercancel={drop}
          onkeydown={(e) => key(e, i, 'size')}
        ></button>
      {/if}
    </div>
  {/each}
</div>

<style>
  /* The boxes the script places and drags; outside them a click reaches
     the video. */
  @layer base {
    .ovl {
      position: absolute !important;
      overflow: hidden !important;
      pointer-events: none !important;
    }

    canvas {
      position: absolute !important;
      inset: 0 !important;
    }

    .box {
      position: absolute !important;
      pointer-events: auto !important;
      touch-action: none !important;
    }

    .grip {
      position: absolute !important;
      touch-action: none !important;
    }
  }

  @layer windows11 {
    canvas {
      width: 100%;
      height: 100%;
    }

    .box {
      cursor: move;
      border-radius: 2px;
    }

    .box:hover {
      outline: 1px dashed color-mix(in srgb, var(--on-stage) 70%, transparent);
    }

    /* An image that cannot be shown: a dashed box with its file name. */
    .box.missing {
      display: flex;
      align-items: center;
      justify-content: center;
      box-sizing: border-box;
      padding: 4px;
      border: 1px dashed var(--on-stage);
      background: color-mix(in srgb, var(--stage) 50%, transparent);
    }

    .file {
      overflow: hidden;
      max-width: 100%;
      color: var(--on-stage);
      font-size: 12px;
      text-overflow: ellipsis;
      white-space: nowrap;
    }

    .box.on {
      outline: 2px solid var(--acc);
    }

    .box.moving {
      cursor: grabbing;
    }

    .box:focus-visible {
      outline: 2px solid var(--on-stage);
      outline-offset: 2px;
    }

    /* The corner that sizes it, inside the box (an overlay on the edge of the
       frame keeps it whole). */
    .grip {
      right: 0;
      bottom: 0;
      width: 12px;
      height: 12px;
      border-radius: 2px;
      background: var(--acc);
      border: 1px solid var(--stage);
      cursor: nwse-resize;
      transform: translate(4px, 4px);
    }

    .grip:focus-visible {
      outline: 2px solid var(--on-stage);
      outline-offset: 1px;
    }
  }
</style>
