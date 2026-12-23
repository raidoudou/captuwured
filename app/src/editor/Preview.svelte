<script lang="ts">
  import { onMount, type Snippet } from 'svelte'

  import { editorProxy, onEditorProxyProgress, thumbUrl, type Unlisten } from '../lib/api'
  import { formatNumber, t } from '../lib/i18n.svelte'
  import type { EditFormat, EditorView } from '../lib/types'
  import WaitingBars from '../lib/WaitingBars.svelte'
  import { formatTag } from './edit'
  import { vignetteGradient } from './look'
  import type { Player } from './player'

  // The image of the clip: the original itself in a muted `<video>` (its
  // sound is the player's tracks). When the window cannot play it (HEVC
  // without the Windows extension: an error, or no picture 3 s after the
  // video started loading), the preview copy is asked for (`editor_proxy`),
  // with its progress, and played from the same position. Remounted for each
  // clip (`{#key}` of the page).
  //
  // « Vertical · fond flou »: the video is drawn at the width of a 9:16 box,
  // centred, and the overlay goes under it (the blurred background).
  let {
    view,
    player,
    format,
    look = { filter: 'none', vignette: 0 },
    overlay,
    above,
  }: {
    view: EditorView
    player: Player
    format: EditFormat
    /// The look, as `cssPreview` gives it: a filter on the video, a vignette
    /// over it (an approximation of the export).
    look?: { filter: string; vignette: number }
    /// Drawn in the box of the image (the frames), or of the 9:16
    /// composition under the image (the blurred background).
    overlay?: Snippet<[{ width: number; height: number; video: HTMLVideoElement }]>
    /// Drawn over the image, in the same box, whatever the format (the
    /// overlays of the copy).
    above?: Snippet<[{ width: number; height: number }]>
  } = $props()

  /// How long the clip may take to show a picture before the copy is asked.
  const NO_PICTURE_MS = 3000

  let video: HTMLVideoElement
  // svelte-ignore state_referenced_locally
  let src = $state(view.source_url)
  let proxy = $state<'none' | 'making' | 'ready'>('none')
  let progress = $state(0)
  let failure = $state<string | null>(null)
  let stageWidth = $state(0)
  let stageHeight = $state(0)
  let videoWidth = $state(0)
  let videoHeight = $state(0)
  /// The position to go back to once the copy is loaded, ms.
  let resumeAt: number | null = null
  let gone = false

  let tag = $derived(formatTag(format, view.width, view.height))
  let blur = $derived(format.kind === 'vertical_blur')
  /// The box of the image in the stage (`object-fit: contain`); with the
  /// blurred background, the 9:16 box of the composition.
  let box = $derived.by(() => {
    const w = blur ? 9 : videoWidth || view.width
    const h = blur ? 16 : videoHeight || view.height
    if (!w || !h || !stageWidth || !stageHeight) return { width: 0, height: 0 }
    const scale = Math.min(stageWidth / w, stageHeight / h)
    return { width: Math.round(w * scale), height: Math.round(h * scale) }
  })

  const hasPicture = () => video.readyState >= 2 && video.videoWidth > 0

  async function useProxy(): Promise<void> {
    if (proxy !== 'none' || gone) return
    proxy = 'making'
    progress = 0
    resumeAt = player.position
    let unlisten: Unlisten | undefined
    try {
      unlisten = await onEditorProxyProgress(({ progress: p }) => (progress = p))
      const url = await editorProxy(view.item.id)
      if (gone) return
      proxy = 'ready'
      src = url
    } catch (e) {
      if (!gone) failure = t('editor.preview.unplayable', { error: String(e) })
    } finally {
      unlisten?.()
    }
  }

  function onError(): void {
    if (proxy === 'none') void useProxy()
    else if (proxy === 'ready') failure = t('editor.preview.proxy_unplayable')
  }

  let timer: ReturnType<typeof setTimeout> | undefined

  /// No picture `NO_PICTURE_MS` after the video started loading (or after
  /// its size is known): the window cannot play it, the copy is asked.
  function watchPicture(): void {
    clearTimeout(timer)
    if (proxy !== 'none' || gone) return
    timer = setTimeout(() => {
      if (!hasPicture() && proxy === 'none') void useProxy()
    }, NO_PICTURE_MS)
  }

  function onMetadata(): void {
    videoWidth = video.videoWidth
    videoHeight = video.videoHeight
    if (resumeAt !== null) {
      player.seek(resumeAt)
      resumeAt = null
    }
    watchPicture()
  }

  /// The `<video>`, for the overlay, once mounted.
  let mounted = $state.raw<HTMLVideoElement | null>(null)

  onMount(() => {
    player.attach(video)
    mounted = video
    return () => {
      gone = true
      clearTimeout(timer)
    }
  })
</script>

<div class="stage" data-part="preview" bind:clientWidth={stageWidth} bind:clientHeight={stageHeight}>
  <video
    bind:this={video}
    data-part="preview-video"
    class:portrait={blur}
    style:width={blur ? `${box.width}px` : null}
    style:height={blur ? `${box.height}px` : null}
    style:filter={look.filter === 'none' ? null : look.filter}
    {src}
    poster={thumbUrl(view.item)}
    muted
    playsinline
    preload="auto"
    disablepictureinpicture
    onerror={onError}
    onloadstart={watchPicture}
    onloadedmetadata={onMetadata}
    onclick={() => player.toggle()}
  ></video>
  {#if look.vignette > 0 && box.width > 0}
    <div
      class="vignette"
      data-part="preview-vignette"
      style:width="{box.width}px"
      style:height="{box.height}px"
      style:background={vignetteGradient(look.vignette)}
      aria-hidden="true"
    ></div>
  {/if}
  {#if overlay && mounted && box.width > 0}
    <!-- The blurred background is part of the picture: it gets the look too. -->
    <div
      class="layer"
      data-part="preview-layer"
      class:under={blur}
      style:width="{box.width}px"
      style:height="{box.height}px"
      style:filter={blur && look.filter !== 'none' ? look.filter : null}
    >
      {@render overlay({ ...box, video: mounted })}
    </div>
  {/if}
  {#if above && box.width > 0}
    <div class="layer" data-part="preview-layer" style:width="{box.width}px" style:height="{box.height}px">
      {@render above(box)}
    </div>
  {/if}
  <span class="tag" data-part="preview-tag">{tag}</span>
  {#if failure}
    <div class="message" data-part="preview-message" role="alert">{failure}</div>
  {:else if proxy === 'making'}
    <div class="message" data-part="preview-message" role="status">
      <WaitingBars />
      <span>{t('editor.preview.making')}</span>
      <progress data-part="preview-progress" max="1" value={progress} aria-label={t('editor.preview.proxy')}></progress>
      <span class="pct">{formatNumber(Math.round(progress * 100) / 100, { style: 'percent' })}</span>
    </div>
  {/if}
</div>

<style>
  /* The video stage: the boxes the script sizes are placed in it. */
  @layer base {
    .stage {
      position: relative !important;
    }

    video {
      position: absolute !important;
      inset: 0 !important;
    }

    video.portrait {
      inset: auto !important;
      position: relative !important;
    }

    .vignette {
      position: relative !important;
      pointer-events: none !important;
    }

    .layer {
      position: relative !important;
      pointer-events: none !important;
    }

    .tag {
      pointer-events: none !important;
    }
  }

  @layer windows11 {
    .stage {
      flex: 1;
      min-height: 0;
      border-radius: 7px;
      overflow: hidden;
      background: var(--stage);
      color: var(--on-stage);
      display: grid;
      place-items: center;
    }

    video {
      width: 100%;
      height: 100%;
      object-fit: contain;
    }

    /* The 9:16 composition: the image at the width of the box, centred. */
    video.portrait {
      z-index: 1;
      grid-area: 1 / 1;
    }

    /* The vignette of the look: the corners darkened, over the image (its
       gradient is the script's, as dark as the export). */
    .vignette {
      grid-area: 1 / 1;
      z-index: 1;
    }

    /* A click outside the frames reaches the video (play / pause):
       `pointer-events: none` in the base layer. */
    .layer {
      grid-area: 1 / 1;
      z-index: 2;
    }

    .layer.under {
      z-index: 0;
    }

    .tag {
      position: absolute;
      left: 10px;
      top: 10px;
      padding: 3px 8px;
      border-radius: var(--radius-ctl);
      background: var(--scrim);
      color: var(--on-scrim);
      font-size: 12px;
      z-index: 3;
    }

    .message {
      position: relative;
      grid-area: 1 / 1;
      z-index: 3;
      max-width: 46ch;
      padding: 14px 18px;
      border-radius: 7px;
      background: var(--scrim);
      color: var(--on-scrim);
      font-size: 13px;
      text-align: center;
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: 8px;
    }

    progress {
      width: 240px;
      height: 4px;
      appearance: none;
      border: 0;
      border-radius: 2px;
      overflow: hidden;
      background: var(--line-strong);
    }

    progress::-webkit-progress-bar {
      background: var(--line-strong);
    }

    progress::-webkit-progress-value {
      background: var(--acc);
    }

    .pct {
      font-size: 12px;
    }
  }
</style>
