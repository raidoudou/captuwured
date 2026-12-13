<script lang="ts">
  import { onMount, type Snippet } from 'svelte'

  import { editorProxy, onEditorProxyProgress, type Unlisten } from '../lib/api'
  import type { EditFormat, EditorView } from '../lib/types'
  import { formatTag } from './edit'
  import type { Player } from './player'

  // The image of the clip: the original itself in a muted `<video>` (its
  // sound is the player's tracks). When the window cannot play it (HEVC
  // without the Windows extension: an error, or no picture 3 s after the
  // start), the preview copy is asked for (`editor_proxy`), with its
  // progress, and played from the same position. Remounted for each clip
  // (`{#key}` of the page).
  let {
    view,
    player,
    format,
    overlay,
  }: {
    view: EditorView
    player: Player
    format: EditFormat
    /// Drawn over the image, in its box (the frame of the vertical format).
    overlay?: Snippet<[{ width: number; height: number }]>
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
  /// The box of the image in the stage (`object-fit: contain`).
  let box = $derived.by(() => {
    const w = videoWidth || view.width
    const h = videoHeight || view.height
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
      if (!gone) failure = `La vidéo ne peut pas être lue dans cette fenêtre. ${String(e)}`
    } finally {
      unlisten?.()
    }
  }

  function onError(): void {
    if (proxy === 'none') void useProxy()
    else if (proxy === 'ready') failure = 'La copie d’aperçu ne peut pas être lue dans cette fenêtre.'
  }

  function onMetadata(): void {
    videoWidth = video.videoWidth
    videoHeight = video.videoHeight
    if (resumeAt !== null) {
      player.seek(resumeAt)
      resumeAt = null
    }
  }

  onMount(() => {
    player.attach(video)
    const timer = setTimeout(() => {
      if (!hasPicture() && proxy === 'none') void useProxy()
    }, NO_PICTURE_MS)
    return () => {
      gone = true
      clearTimeout(timer)
    }
  })
</script>

<div class="stage" bind:clientWidth={stageWidth} bind:clientHeight={stageHeight}>
  <video
    bind:this={video}
    {src}
    muted
    playsinline
    preload="auto"
    disablepictureinpicture
    onerror={onError}
    onloadedmetadata={onMetadata}
    onclick={() => player.toggle()}
  ></video>
  {#if overlay && box.width > 0}
    <div class="layer" style:width="{box.width}px" style:height="{box.height}px">
      {@render overlay(box)}
    </div>
  {/if}
  <span class="tag">{tag}</span>
  {#if failure}
    <div class="message" role="alert">{failure}</div>
  {:else if proxy === 'making'}
    <div class="message" role="status">
      <span>Préparation d’une copie d’aperçu que cette fenêtre peut lire…</span>
      <progress max="1" value={progress} aria-label="Copie d’aperçu"></progress>
      <span class="pct">{Math.round(progress * 100)} %</span>
    </div>
  {/if}
</div>

<style>
  .stage {
    position: relative;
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
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  .layer {
    position: relative;
  }

  .tag {
    position: absolute;
    left: 10px;
    top: 10px;
    padding: 3px 8px;
    border-radius: 4px;
    background: var(--scrim);
    color: var(--on-scrim);
    font-size: 12px;
    pointer-events: none;
  }

  .message {
    position: relative;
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
</style>
