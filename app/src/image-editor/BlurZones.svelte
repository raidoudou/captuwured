<script lang="ts">
  import Icon from '../lib/Icon.svelte'
  import { t } from '../lib/i18n.svelte'
  import type { Rect } from '../lib/types'
  import { dragZone, MIN_BLUR_SIDE } from './imageEdit'

  // « Blur a zone », over the whole screenshot (`width` × `height`: the box
  // of the image, CSS pixels): the zones blurred, each with its button to
  // delete it, and a new one drawn by dragging (given at release,
  // `onadd`). The part the crop leaves out is dimmed. A click without a drag
  // draws nothing.
  let {
    width,
    height,
    source,
    zones,
    crop,
    full,
    onadd,
    onremove,
  }: {
    width: number
    height: number
    /// The size of the screenshot, in its pixels (what the zones are in).
    source: { width: number; height: number }
    zones: Rect[]
    crop: Rect | null
    /// No more zone can be drawn.
    full: boolean
    onadd: (zone: Rect) => void
    onremove: (index: number) => void
  } = $props()

  let scale = $derived(source.width > 0 ? width / source.width : 0)
  /// The zone being drawn, in pixels of the screenshot.
  let drawing = $state.raw<Rect | null>(null)
  let from: { x: number; y: number } | null = null

  const px = (n: number) => `${n * scale}px`

  /// The point of the screenshot under the pointer.
  function at(event: PointerEvent, surface: HTMLElement): { x: number; y: number } {
    const box = surface.getBoundingClientRect()
    return { x: (event.clientX - box.left) / scale, y: (event.clientY - box.top) / scale }
  }

  function start(event: PointerEvent): void {
    if (event.button !== 0 || full || scale === 0) return
    event.preventDefault()
    const surface = event.currentTarget as HTMLElement
    surface.setPointerCapture(event.pointerId)
    from = at(event, surface)
    drawing = null
  }

  function move(event: PointerEvent): void {
    if (!from) return
    drawing = dragZone(from, at(event, event.currentTarget as HTMLElement), source.width, source.height)
  }

  function end(): void {
    const zone = drawing
    from = null
    drawing = null
    if (zone && zone.w >= MIN_BLUR_SIDE && zone.h >= MIN_BLUR_SIDE) onadd(zone)
  }
</script>

<div class="zones" data-part="blur-zones" style:width="{width}px" style:height="{height}px">
  {#if crop}
    <div class="crop" data-part="blur-crop" style:left={px(crop.x)} style:top={px(crop.y)} style:width={px(crop.w)} style:height={px(crop.h)}></div>
  {/if}
  <div
    class="surface"
    data-part="blur-surface"
    class:full
    role="application"
    aria-label={t('image_editor.blur.draw')}
    title={full ? t('image_editor.blur.full', { count: zones.length }) : t('image_editor.blur.hint')}
    onpointerdown={start}
    onpointermove={move}
    onpointerup={end}
    onpointercancel={() => {
      from = null
      drawing = null
    }}
  ></div>
  {#each zones as zone, i (i)}
    <div class="zone" data-part="blur-zone" style:left={px(zone.x)} style:top={px(zone.y)} style:width={px(zone.w)} style:height={px(zone.h)}>
      <button class="del" data-part="blur-zone-delete" aria-label={t('image_editor.blur.delete', { n: i + 1 })} title={t('image_editor.blur.delete', { n: i + 1 })} onclick={() => onremove(i)}>
        <Icon name="x" size={12} exact />
      </button>
    </div>
  {/each}
  {#if drawing}
    <div
      class="zone new"
      data-part="blur-zone-draft"
      style:left={px(drawing.x)}
      style:top={px(drawing.y)}
      style:width={px(drawing.w)}
      style:height={px(drawing.h)}
    ></div>
  {/if}
</div>

<style>
  /* The zones the script places, the drawing surface under them, and
     their delete buttons that still take the clicks. */
  @layer base {
    .zones {
      position: relative !important;
      overflow: hidden !important;
    }

    .crop {
      position: absolute !important;
      pointer-events: none !important;
    }

    .surface {
      position: absolute !important;
      inset: 0 !important;
      touch-action: none !important;
    }

    .zone {
      position: absolute !important;
      pointer-events: none !important;
    }

    .del {
      position: absolute !important;
      pointer-events: auto !important;
    }
  }

  @layer windows11 {
    .crop {
      border: 2px dashed var(--acc);
      box-shadow: 0 0 0 9999px var(--scrim);
    }

    .surface {
      cursor: crosshair;
    }

    .surface.full {
      cursor: not-allowed;
    }

    /* Frosted: roughly what the copy will show. */
    .zone {
      border: 2px solid var(--acc);
      border-radius: 2px;
      backdrop-filter: blur(8px);
    }

    .zone.new {
      border-style: dashed;
    }

    .del {
      right: -1px;
      top: -1px;
      width: 22px;
      height: 22px;
      display: grid;
      place-items: center;
      border-radius: 0 0 0 4px;
      background: var(--acc);
      color: var(--on-acc);
    }

    .del:hover {
      filter: brightness(1.1);
    }

    .del:focus-visible {
      outline: 2px solid var(--on-stage);
      outline-offset: 1px;
    }
  }
</style>
