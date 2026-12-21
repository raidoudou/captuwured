<script lang="ts">
  import { formatNumber, t } from '../lib/i18n.svelte'
  import type { EditFormat, Rect } from '../lib/types'
  import { clampCenter, dragCrop, verticalFrame, type Grip } from './frame'

  // Drawn over the preview, in the box of the image (`overlay` of Preview):
  // - « Vertical · rognage »: the 9:16 frame on the whole height, dragged
  //   left and right (arrows at the keyboard), the rest dimmed. The frame
  //   moves freely while dragged; it is given at release (`oncenter`).
  // - « Original » with « Rogner… »: the crop being drawn (`draft`), with
  //   grips at the corners and on the sides, at the proportions `ratio`;
  //   each move is given at once (`ondraft`), the page validates.
  // - « Original » rogné, outside « Rogner… »: the part left out dimmed.
  // - « Vertical · fond flou »: the same video, blurred, behind the image
  //   (drawn in a small canvas, blurred by CSS).
  let {
    width,
    height,
    video,
    format,
    source,
    draft,
    ratio,
    oncenter,
    onslide,
    ondraft,
  }: {
    /// The box, in CSS pixels.
    width: number
    height: number
    /// The video (the blurred background); none for a screenshot.
    video?: HTMLVideoElement | null
    format: EditFormat
    /// The size of the clip, in its pixels.
    source: { width: number; height: number }
    /// The crop being drawn (« Rogner… » open), else `null`.
    draft: Rect | null
    ratio: number | null
    oncenter: (center: number, merge?: string) => void
    /// The centre of the vertical frame while it is dragged, at each move;
    /// `null` once it is let go (`oncenter` gave it just before, if moved).
    onslide?: (center: number | null) => void
    ondraft: (crop: Rect) => void
  } = $props()

  /// Arrow keys: 1 % of the width for the vertical frame (10 % with Shift);
  /// 10 px of the clip for the crop (100 px with Shift).
  const CENTER_STEP = 0.01
  const CROP_STEP = 10

  let scale = $derived(source.width > 0 ? width / source.width : 0)
  /// The vertical frame being dragged: its centre.
  let sliding = $state<number | null>(null)
  let pull: { grip: Grip; start: Rect; x: number; y: number } | null = null
  let slideFrom: { center: number; x: number } | null = null

  let center = $derived(format.kind === 'vertical_crop' ? (sliding ?? format.center_x) : 0.5)
  let frame = $derived(
    format.kind === 'vertical_crop' ? verticalFrame(center, source.width, source.height) : null,
  )
  let shown = $derived(draft ?? (format.kind === 'original' ? format.crop : null))

  const px = (n: number) => `${n * scale}px`

  function grabFrame(event: PointerEvent): void {
    if (event.button !== 0 || format.kind !== 'vertical_crop') return
    event.preventDefault()
    const target = event.currentTarget as HTMLElement
    target.setPointerCapture(event.pointerId)
    // The arrows then go on from where the mouse left it.
    target.focus({ preventScroll: true })
    slideFrom = { center: format.center_x, x: event.clientX }
    sliding = format.center_x
    onslide?.(sliding)
  }

  function slide(event: PointerEvent): void {
    if (!slideFrom || scale === 0) return
    const dx = (event.clientX - slideFrom.x) / scale / source.width
    sliding = clampCenter(slideFrom.center + dx, source.width, source.height)
    onslide?.(sliding)
  }

  function dropFrame(): void {
    const done = sliding
    slideFrom = null
    sliding = null
    if (done !== null && format.kind === 'vertical_crop' && done !== format.center_x) oncenter(done)
    if (done !== null) onslide?.(null)
  }

  function frameKey(event: KeyboardEvent): void {
    if (format.kind !== 'vertical_crop') return
    const step = event.shiftKey ? CENTER_STEP * 10 : CENTER_STEP
    const now = clampCenter(format.center_x, source.width, source.height)
    const to: Record<string, number> = { ArrowLeft: now - step, ArrowRight: now + step, Home: 0, End: 1 }
    if (!(event.key in to)) return
    event.preventDefault()
    const next = clampCenter(to[event.key], source.width, source.height)
    if (next !== format.center_x) oncenter(next, 'frame')
  }

  function grabCrop(event: PointerEvent, grip: Grip): void {
    if (event.button !== 0 || !draft) return
    event.preventDefault()
    event.stopPropagation()
    const target = event.currentTarget as HTMLElement
    target.setPointerCapture(event.pointerId)
    if (target.tabIndex >= 0) target.focus({ preventScroll: true })
    pull = { grip, start: draft, x: event.clientX, y: event.clientY }
  }

  function pullCrop(event: PointerEvent): void {
    if (!pull || scale === 0) return
    const dx = (event.clientX - pull.x) / scale
    const dy = (event.clientY - pull.y) / scale
    ondraft(dragCrop(pull.start, pull.grip, dx, dy, source.width, source.height, ratio))
  }

  function cropKey(event: KeyboardEvent, grip: Grip): void {
    if (!draft) return
    const step = event.shiftKey ? CROP_STEP * 10 : CROP_STEP
    const moves: Record<string, [number, number]> = {
      ArrowLeft: [-step, 0],
      ArrowRight: [step, 0],
      ArrowUp: [0, -step],
      ArrowDown: [0, step],
    }
    const move = moves[event.key]
    if (!move) return
    event.preventDefault()
    ondraft(dragCrop(draft, grip, move[0], move[1], source.width, source.height, ratio))
  }

  const GRIPS: Grip[] = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w']

  /// Draws the video, covering the canvas, as the frames come (or the
  /// position moves while paused); the CSS blurs it.
  function background(canvas: HTMLCanvasElement, of: HTMLVideoElement) {
    let raf = 0
    let last = -1
    const draw = () => {
      raf = requestAnimationFrame(draw)
      const v = of
      if (v.readyState < 2 || !v.videoWidth || v.currentTime === last) return
      last = v.currentTime
      const g = canvas.getContext('2d')
      if (!g) return
      const s = Math.max(canvas.width / v.videoWidth, canvas.height / v.videoHeight)
      const w = v.videoWidth * s
      const h = v.videoHeight * s
      g.drawImage(v, (canvas.width - w) / 2, (canvas.height - h) / 2, w, h)
    }
    draw()
    return {
      update(next: HTMLVideoElement) {
        of = next
        last = -1
      },
      destroy() {
        cancelAnimationFrame(raf)
      },
    }
  }
</script>

<div class="ov" data-part="frame-overlay" style:width="{width}px" style:height="{height}px">
  {#if format.kind === 'vertical_blur' && video}
    <!-- As strong as the export's (`avgblur` 10 twice at 270 px wide): about 3 % of the width. -->
    <canvas
      class="blur"
      data-part="frame-blur"
      width="90"
      height="160"
      style:filter="blur({Math.max(2, width * 0.03)}px)"
      use:background={video}
      aria-hidden="true"
    ></canvas>
  {:else if frame}
    <div
      class="vframe"
      data-part="vertical-frame"
      class:moving={sliding !== null}
      style:left={px(frame.x)}
      style:top={px(frame.y)}
      style:width={px(frame.w)}
      style:height={px(frame.h)}
      role="slider"
      tabindex="0"
      aria-label={t('editor.frame.vertical')}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(center * 100)}
      aria-valuetext={t('editor.frame.of_width', { percent: formatNumber(Math.round(center * 100) / 100, { style: 'percent' }) })}
      title={t('editor.frame.drag')}
      onpointerdown={grabFrame}
      onpointermove={slide}
      onpointerup={dropFrame}
      onpointercancel={dropFrame}
      onkeydown={frameKey}
    ></div>
  {:else if shown}
    <div
      class="crop"
      data-part="crop-frame"
      class:editing={draft !== null}
      style:left={px(shown.x)}
      style:top={px(shown.y)}
      style:width={px(shown.w)}
      style:height={px(shown.h)}
    >
      {#if draft}
        <button
          class="body"
          data-part="crop-move"
          aria-label={t('editor.frame.crop', { size: `${draft.w}×${draft.h}` })}
          onpointerdown={(e) => grabCrop(e, 'move')}
          onpointermove={pullCrop}
          onpointerup={() => (pull = null)}
          onpointercancel={() => (pull = null)}
          onkeydown={(e) => cropKey(e, 'move')}
        ></button>
        <span class="third v1" data-part="crop-third"></span><span class="third v2" data-part="crop-third"></span><span class="third h1" data-part="crop-third"></span><span class="third h2" data-part="crop-third"></span>
        {#each GRIPS as grip (grip)}
          {#if grip === 'se'}
            <button
              class="grip se"
              data-part="crop-grip"
              aria-label={t('editor.frame.corner')}
              onpointerdown={(e) => grabCrop(e, grip)}
              onpointermove={pullCrop}
              onpointerup={() => (pull = null)}
              onpointercancel={() => (pull = null)}
              onkeydown={(e) => cropKey(e, 'se')}
            ></button>
          {:else}
            <div
              class="grip {grip}"
              data-part="crop-grip"
              aria-hidden="true"
              onpointerdown={(e) => grabCrop(e, grip)}
              onpointermove={pullCrop}
              onpointerup={() => (pull = null)}
              onpointercancel={() => (pull = null)}
            ></div>
          {/if}
        {/each}
        <span class="size" data-part="crop-size" aria-hidden="true">{draft.w}×{draft.h}</span>
      {/if}
    </div>
  {/if}
</div>

<style>
  /* The frames the script places and drags, and what lets the clicks
     through to the video. */
  @layer base {
    .ov {
      position: relative !important;
      overflow: hidden !important;
      pointer-events: none !important;
    }

    .blur {
      position: absolute !important;
      inset: 0 !important;
    }

    .vframe,
    .crop {
      position: absolute !important;
    }

    .vframe {
      pointer-events: auto !important;
      touch-action: none !important;
    }

    .crop.editing {
      pointer-events: auto !important;
    }

    .body {
      position: absolute !important;
      inset: 0 !important;
      touch-action: none !important;
    }

    .third {
      position: absolute !important;
      pointer-events: none !important;
    }

    .grip {
      position: absolute !important;
      touch-action: none !important;
    }

    .size {
      pointer-events: none !important;
    }
  }

  @layer windows11 {
    .blur {
      width: 100%;
      height: 100%;
      /* The blurred edges stay outside the box. */
      transform: scale(1.12);
    }

    .vframe,
    .crop {
      border: 2px solid var(--acc);
      box-shadow: 0 0 0 9999px var(--scrim);
    }

    .vframe {
      cursor: grab;
    }

    .vframe.moving {
      cursor: grabbing;
    }

    /* The two side grips of the mockup. */
    .vframe::before,
    .vframe::after {
      content: '';
      position: absolute;
      top: 50%;
      width: 6px;
      height: 28px;
      margin-top: -14px;
      border-radius: 3px;
      background: var(--acc);
    }

    .vframe::before {
      left: -4px;
    }

    .vframe::after {
      right: -4px;
    }

    .vframe:focus-visible,
    .body:focus-visible {
      outline: 2px solid var(--on-stage);
      outline-offset: 2px;
    }

    .crop:not(.editing) {
      border-style: dashed;
    }

    .body {
      cursor: move;
    }

    .third {
      background: color-mix(in srgb, var(--on-stage) 35%, transparent);
    }

    .third.v1,
    .third.v2 {
      top: 0;
      bottom: 0;
      width: 1px;
    }

    .third.v1 {
      left: 33.33%;
    }

    .third.v2 {
      left: 66.67%;
    }

    .third.h1,
    .third.h2 {
      left: 0;
      right: 0;
      height: 1px;
    }

    .third.h1 {
      top: 33.33%;
    }

    .third.h2 {
      top: 66.67%;
    }

    /* Inside the frame, so a frame on the edge of the image keeps them whole. */
    .grip {
      width: 12px;
      height: 12px;
      border-radius: 2px;
      background: var(--acc);
      border: 1px solid var(--stage);
      transform: translate(var(--gx, -6px), var(--gy, -6px));
    }

    .grip.nw,
    .grip.w,
    .grip.sw {
      --gx: -2px;
    }

    .grip.ne,
    .grip.e,
    .grip.se {
      --gx: -10px;
    }

    .grip.nw,
    .grip.n,
    .grip.ne {
      --gy: -2px;
    }

    .grip.sw,
    .grip.s,
    .grip.se {
      --gy: -10px;
    }

    .grip:focus-visible {
      outline: 2px solid var(--on-stage);
      outline-offset: 1px;
    }

    .grip.nw,
    .grip.n,
    .grip.ne {
      top: 0;
    }

    .grip.sw,
    .grip.s,
    .grip.se {
      top: 100%;
    }

    .grip.w,
    .grip.e {
      top: 50%;
    }

    .grip.nw,
    .grip.w,
    .grip.sw {
      left: 0;
    }

    .grip.ne,
    .grip.e,
    .grip.se {
      left: 100%;
    }

    .grip.n,
    .grip.s {
      left: 50%;
    }

    .grip.nw,
    .grip.se {
      cursor: nwse-resize;
    }

    .grip.ne,
    .grip.sw {
      cursor: nesw-resize;
    }

    .grip.n,
    .grip.s {
      cursor: ns-resize;
    }

    .grip.e,
    .grip.w {
      cursor: ew-resize;
    }

    .size {
      position: absolute;
      left: 6px;
      top: 6px;
      padding: 2px 6px;
      border-radius: var(--radius-ctl);
      background: var(--scrim);
      color: var(--on-scrim);
      font-size: 11.5px;
    }
  }
</style>
