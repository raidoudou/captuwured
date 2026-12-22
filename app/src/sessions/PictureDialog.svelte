<script lang="ts">
  import { onMount } from 'svelte'
  import { SvelteSet } from 'svelte/reactivity'

  import { pictureUrl, sessionPictureCopy, sessionPictureSave } from '../lib/api'
  import { formatTime } from '../lib/format'
  import { t } from '../lib/i18n.svelte'
  import Icon from '../lib/Icon.svelte'
  import type { MediaItem, SessionDetail } from '../lib/types'
  import { nearScreen } from '../library/nearScreen'
  import Thumb from '../library/Thumb.svelte'
  import { drawStill, LOOKS } from './looks'
  import { timing, type Scene } from './looks/story'
  import { PICTURE, proposed, readTheme, toggled, type Loaded } from './picture'

  // « Create a picture »: the picture of the session as it will be, the
  // media to choose for it, then Copy (to paste in Discord) or Save.
  let { session, onclose }: { session: SessionDetail; onclose: () => void } = $props()

  let dialog: HTMLDialogElement
  let canvas: HTMLCanvasElement
  let copyButton: HTMLButtonElement

  let chosen = $state.raw<number[]>((() => proposed(session.media))())
  let full = $state(false)
  let busy = $state(false)
  /// What the last button did, or could not do; computed when shown.
  let said = $state<{ error: boolean; text: () => string } | null>(null)
  const near = new SvelteSet<number>()

  /// The images asked for, by address: a media put back is not read again.
  const images = new Map<string, Promise<Loaded | null>>()
  function load(item: MediaItem): Promise<Loaded | null> {
    const url = pictureUrl(item)
    let loading = images.get(url)
    if (!loading) {
      const image = new Image()
      // Without it the canvas could no longer be read.
      image.crossOrigin = 'anonymous'
      image.src = url
      loading = image.decode().then(
        () => ({ source: image, width: image.naturalWidth, height: image.naturalHeight }),
        () => {
          images.delete(url)
          return null
        },
      )
      images.set(url, loading)
    }
    return loading
  }

  async function scene(shown: SessionDetail, ids: number[]): Promise<Scene> {
    const items = shown.media.filter((item) => ids.includes(item.id))
    const loaded = await Promise.all(items.map(load))
    return { session: shown, shown: items.map((item, i) => ({ item, image: () => loaded[i] })), theme: readTheme(), pace: 'video', ...PICTURE }
  }

  // The preview; the last choice wins.
  let drawing = 0
  $effect(() => {
    const [shown, ids] = [session, chosen]
    const call = ++drawing
    void scene(shown, ids).then((made) => {
      const g = canvas?.getContext('2d')
      if (g && call === drawing) LOOKS.film(g, made, timing(made.shown.length, made.pace).length)
    })
  })

  onMount(() => {
    dialog.showModal()
    copyButton.focus()
  })

  function choose(id: number) {
    said = null
    const next = toggled(chosen, id)
    full = next === null
    if (next) chosen = next
  }

  /// `action` on the PNG; it answers what to say (`null`: nothing).
  async function make(action: (png: Uint8Array) => Promise<(() => string) | null>) {
    if (busy) return
    busy = true
    said = null
    full = false
    try {
      const done = await action(await drawStill('film', await scene(session, chosen)))
      if (done) said = { error: false, text: done }
    } catch (e) {
      const text = String(e)
      said = { error: true, text: () => text }
    } finally {
      busy = false
    }
  }

  const copy = () =>
    make(async (png) => {
      await sessionPictureCopy(png)
      return () => t('sessions.picture.copied')
    })

  const save = () =>
    make(async (png) => {
      const path = await sessionPictureSave(png, session.start.slice(0, 10))
      if (path === null) return null
      const name = path.slice(path.lastIndexOf('\\') + 1)
      return () => t('sessions.picture.saved', { name })
    })

  const label = (item: MediaItem) => {
    const time = formatTime(item.taken_at)
    return item.kind === 'clip' ? t('sessions.point.clip', { time }) : t('sessions.point.screenshot', { time })
  }
</script>

<dialog data-part="dialog" bind:this={dialog} {onclose} aria-labelledby="picture-title">
  <h2 data-part="dialog-title" id="picture-title" class="display">{t('sessions.picture.title')}</h2>
  <canvas data-part="session-picture" bind:this={canvas} width={PICTURE.width} height={PICTURE.height} aria-label={t('sessions.picture.preview')}></canvas>
  <p class="hint" data-part="session-picture-hint" class:full role={full ? 'alert' : undefined}>
    {full ? t('sessions.picture.full') : t('sessions.picture.choose')}
  </p>
  <ul data-part="session-picture-media" data-near-root aria-label={t('sessions.picture.media')}>
    {#each session.media as item (item.id)}
      <li data-part="session-picture-item" use:nearScreen={(isNear) => isNear && near.add(item.id)}>
        <button
          class="choice"
          data-part="session-picture-choice"
          aria-pressed={chosen.includes(item.id)}
          aria-label={label(item)}
          title={label(item)}
          onclick={() => choose(item.id)}
        >
          <Thumb {item} near={near.has(item.id)} icon={18} />
          {#if chosen.includes(item.id)}<span class="mark" data-part="session-picture-mark"><Icon name="check" size={12} exact /></span>{/if}
        </button>
      </li>
    {/each}
  </ul>
  <div class="actions" data-part="dialog-actions">
    <p class="said" data-part="session-picture-status" class:error={said?.error} role="status">{said?.text() ?? ''}</p>
    <button class="btn pri" bind:this={copyButton} disabled={busy} aria-busy={busy} onclick={() => void copy()}
      ><Icon name="copy" size={14} />{t('sessions.picture.copy')}</button
    >
    <button class="btn" disabled={busy} onclick={() => void save()}>{t('sessions.picture.save')}</button>
    <button class="btn" onclick={() => dialog.close()}>{t('common.close')}</button>
  </div>
</dialog>

<style>
  @layer windows11 {
    dialog {
      width: min(860px, calc(100vw - 48px));
      max-height: calc(100vh - 32px);
      padding: 20px 24px;
      overflow: auto;
      border: 1px solid var(--line);
      border-radius: var(--radius-dialog);
      background: var(--dialog);
      color: var(--tx);
      box-shadow: var(--shadow-menu);
    }

    dialog::backdrop {
      background: var(--backdrop);
    }

    h2 {
      margin: 0 0 12px;
      font-size: 20px;
      line-height: 28px;
    }

    canvas {
      display: block;
      width: auto;
      max-width: 100%;
      height: auto;
      max-height: calc(100vh - 336px);
      min-height: 200px;
      margin: 0 auto;
      border: 1px solid var(--line);
      border-radius: var(--radius-card);
    }

    .hint {
      margin: 12px 0 6px;
      color: var(--mut);
      font-size: 13px;
    }

    .hint.full {
      color: var(--danger);
    }

    ul {
      display: grid;
      grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
      gap: 6px;
      max-height: 122px;
      margin: 0 -4px;
      padding: 4px;
      overflow: auto;
      list-style: none;
    }

    .choice {
      position: relative;
      display: block;
      width: 100%;
      aspect-ratio: 16 / 9;
      padding: 0;
      overflow: hidden;
      border: 0;
      border-radius: 5px;
      background: var(--sub);
      cursor: pointer;
    }

    .choice[aria-pressed='true'] {
      outline: 2px solid var(--acc);
      outline-offset: 1px;
    }

    .choice:focus-visible {
      outline: 2px solid var(--tx);
      outline-offset: 1px;
    }

    .mark {
      position: absolute;
      top: 4px;
      right: 4px;
      display: grid;
      place-items: center;
      width: 18px;
      height: 18px;
      border-radius: 4px;
      background: var(--acc);
      color: var(--on-acc);
    }

    .actions {
      display: flex;
      align-items: center;
      gap: 8px;
      margin-top: 16px;
    }

    .said {
      flex: 1;
      min-width: 0;
      margin: 0;
      color: var(--ok);
      font-size: 13px;
    }

    .said.error {
      color: var(--danger);
    }
  }
</style>
