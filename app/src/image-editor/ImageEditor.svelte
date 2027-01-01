<script lang="ts">
  import { onMount } from 'svelte'

  import { History } from '../editor/edit'
  import { refusal } from '../editor/exporting'
  import { aspectCrop } from '../editor/frame'
  import FrameOverlay from '../editor/FrameOverlay.svelte'
  import { editorKey } from '../editor/keys'
  import { leaving } from '../editor/leaving'
  import { openedAs } from '../editor/opening'
  import Opening from '../editor/Opening.svelte'
  import { lookGone, sameValues, withoutLookName } from '../editor/look'
  import LookPanel from '../editor/LookPanel.svelte'
  import OverlayLayer from '../editor/OverlayLayer.svelte'
  import OverlayPanel from '../editor/OverlayPanel.svelte'
  import {
    addOverlay,
    captureDate,
    imagedLayer,
    loadImage,
    newImage,
    replaceOverlay,
    withLayer,
    type OverlayEnv,
  } from '../editor/overlays'
  import {
    EDITOR_OVERTAKEN,
    editorOverlayPut,
    errorCode,
    errorText,
    IMAGE_TOO_LARGE,
    imageEditorExport,
    imageEditorLoad,
    imageEditorPreview,
    imageEditorReset,
    imageEditorSave,
    libraryRevealPath,
    libraryShow,
    lookDelete,
    lookFileDelete,
    lookImport,
    looksList,
    lookSave,
    NOT_REPLACED,
    overlayImageAdd,
    overlayImageRead,
  } from '../lib/api'
  import Icon from '../lib/Icon.svelte'
  import { t } from '../lib/i18n.svelte'
  import Notices, { type Notice } from '../lib/Notices.svelte'
  import Select from '../lib/Select.svelte'
  import type { ImageEditorView, ImageEditState, ImageExport, LookLeftOut, LookView, MediaItem, Overlay, Rect } from '../lib/types'
  import BlurZones from './BlurZones.svelte'
  import {
    addBlur,
    canBlur,
    IMAGE_OUTPUTS,
    IMAGE_SCALES,
    maxSide,
    outputSize,
    PreviewQueue,
    removeBlur,
    saveBeforeLeave,
    SaveQueue,
    setCrop,
    setImageLook,
    setOutput,
    setScale,
    tooLarge,
  } from './imageEdit'
  import { imageExportOf, trackImageExport } from './imageExports'
  import ImageToolbar from './ImageToolbar.svelte'

  // The screenshot editor, in the frame of the clip editor: the toolbar, the
  // exact preview of the copy (made by the core, asked 200 ms after the last
  // change), the crop frame, the blur zones and the overlays drawn over it,
  // the look and overlays panels at its side, and the export bar (size,
  // file, « Export »). Every change goes through `commit`: kept for Undo /
  // Redo and saved (`image_editor_save`, in order). Mounted for one
  // screenshot (`{#key}` of the page).
  let {
    id,
    onname,
    onclose,
  }: {
    id: number
    /// The name of the screenshot, once loaded (for the title bar).
    onname: (name: string) => void
    onclose: () => void
  } = $props()

  /// Steps of the same key closer than this make one change.
  const MERGE_MS = 1000

  let view = $state.raw<ImageEditorView | null>(null)
  let edit = $state.raw<ImageEditState | null>(null)
  let loadError = $state<string | null>(null)
  let saveError = $state<string | null>(null)
  let actionError = $state<string | null>(null)
  let previewError = $state<string | null>(null)
  let gone = false

  const history = new History<ImageEditState | null>(null)
  let canUndo = $state(false)
  let canRedo = $state(false)
  let lastStep: { key: string; at: number } | null = null
  const saves = new SaveQueue(
    (state) => imageEditorSave(id, state),
    (error) => {
      if (!gone) saveError = error
    },
  )

  /// The exact preview shown (`null` until the first one).
  let previewUrl = $state<string | null>(null)
  let previewing = $state(false)
  const queue = new PreviewQueue(
    (state) => {
      previewing = true
      return imageEditorPreview(id, state)
    },
    (url) => {
      previewing = false
      previewUrl = url
      previewError = null
    },
    (e) => {
      previewing = false
      previewError = refusal(t('image_editor.error.preview'), e)
    },
  )

  /// « Crop… » open: the crop being drawn, its proportions. « Blur a zone »
  /// open.
  let draft = $state.raw<Rect | null>(null)
  let ratio = $state<number | null>(null)
  let blurring = $state(false)
  let whole = $derived(draft !== null || blurring)

  let lookOpen = $state(false)
  let looks = $state.raw<LookView[]>([])
  let looksLeftOut = $state.raw<LookLeftOut[]>([])
  let overlayOpen = $state(false)
  let overlayChosen = $state<number | null>(null)
  let images = $state.raw(new Map<string, HTMLImageElement>())
  const asked = new Set<string>()
  let overlayEnv = $derived<OverlayEnv>({
    game: view?.game ?? '',
    date: captureDate(view?.taken_at ?? ''),
    images,
  })
  let chosenOverlay = $derived(overlayChosen !== null && edit && overlayChosen < edit.overlays.length ? overlayChosen : null)

  /// The export going on, and the copy written (a media of the library for
  /// a PNG, else its path).
  let exporting = $state(false)
  /// « Replace the original »: off each time a screenshot opens. Only a PNG
  /// takes the place of a screenshot.
  let replace = $state(false)
  let replaceable = $derived(edit?.output === 'png')
  let replacing = $derived(replace && replaceable)
  let written = $state.raw<{ item: MediaItem | null; path: string; replaced: boolean } | null>(null)

  let size = $derived(edit ? outputSize(edit) : null)
  let large = $derived(!!edit && tooLarge(edit))

  /// The stage, and the box of the picture in it (`contain`): the whole
  /// screenshot while cropping or blurring, else the copy.
  let stageWidth = $state(0)
  let stageHeight = $state(0)
  let box = $derived.by(() => {
    const w = whole ? (view?.width ?? 0) : (size?.width ?? 0)
    const h = whole ? (view?.height ?? 0) : (size?.height ?? 0)
    if (!w || !h || !stageWidth || !stageHeight) return { width: 0, height: 0 }
    const scale = Math.min(stageWidth / w, stageHeight / h)
    return { width: Math.round(w * scale), height: Math.round(h * scale) }
  })

  let notices = $derived.by(() => {
    const list: Notice[] = []
    if (view?.warning) list.push({ key: 'warning', tone: 'info', text: view.warning })
    if (saveError) {
      list.push({ key: 'save', tone: 'danger', title: t('editor.error.save'), detail: saveError, dismiss: () => (saveError = null) })
    }
    if (previewError) list.push({ key: 'preview', tone: 'danger', text: previewError, dismiss: () => (previewError = null) })
    if (actionError) list.push({ key: 'action', tone: 'danger', text: actionError, dismiss: () => (actionError = null) })
    return list
  })

  // The preview follows the edit.
  $effect(() => {
    if (edit) queue.change(edit)
  })

  function syncHistory(): void {
    canUndo = history.canUndo
    canRedo = history.canRedo
  }

  /// The save to come sent now; resolves once every save is answered (the
  /// page saves the last change before the session closes).
  export function flush(): Promise<void> {
    return saves.flush()
  }

  /// A change made: kept for Undo / Redo, saved. `next === edit` does
  /// nothing; `merge`: the steps of one key close together make one change.
  function commit(next: ImageEditState, merge?: string): void {
    if (!edit || next === edit) return
    const now = Date.now()
    if (merge && lastStep?.key === merge && now - lastStep.at < MERGE_MS && history.canUndo) history.replace(next)
    else history.push(next)
    lastStep = merge ? { key: merge, at: now } : null
    edit = next
    written = null
    syncHistory()
    if (merge) saves.soon(next)
    else saves.save(next)
  }

  function travel(next: ImageEditState | null): void {
    lastStep = null
    draft = null
    edit = next
    written = null
    syncHistory()
    if (next) saves.save(next)
  }

  const undo = () => history.canUndo && travel(history.undo())
  const redo = () => history.canRedo && travel(history.redo())

  // Crop.

  const wholeRect = (): Rect => ({ x: 0, y: 0, w: view?.width ?? 0, h: view?.height ?? 0 })

  function openCrop(): void {
    if (!edit) return
    blurring = false
    ratio = null
    draft = edit.crop ?? wholeRect()
  }

  function chooseRatio(r: number | null): void {
    ratio = r
    if (r && draft) draft = aspectCrop(draft, r)
  }

  function applyCrop(): void {
    if (!edit || !draft) return
    const crop = draft
    draft = null
    commit(setCrop(edit, crop))
  }

  // Looks.

  async function readLooks(): Promise<void> {
    try {
      const listed = await looksList()
      looks = listed.looks
      looksLeftOut = listed.left_out
      // A look of the user deleted: the edit keeps its values, not its name,
      // in its past too (no step: Undo never brings the name back).
      const list = looks
      history.rewrite((s) => (s?.look_name && lookGone(s.look_name, list) ? withoutLookName(s, s.look_name) : s))
      const present = history.present
      if (edit && present && present !== edit) {
        edit = present
        saves.save(present)
      }
    } catch (e) {
      actionError = refusal(t('editor.look.error.list'), e)
    }
  }

  async function saveLook(name: string): Promise<void> {
    if (!edit) return
    const values = edit.look
    const saved = await lookSave(name, values)
    await readLooks()
    if (edit && sameValues(edit.look, values)) commit(setImageLook(edit, values, saved.name))
  }

  async function importLook(): Promise<void> {
    if (await lookImport()) await readLooks()
  }

  async function deleteLook(name: string): Promise<void> {
    await lookDelete(name)
    await readLooks()
  }

  async function deleteLookFile(file: string): Promise<void> {
    await lookFileDelete(file)
    await readLooks()
  }

  // Overlays.

  async function loadOverlayImage(file: string): Promise<HTMLImageElement> {
    const have = images.get(file)
    if (have) return have
    const image = await loadImage(await overlayImageRead(file))
    images = new Map(images).set(file, image)
    return image
  }

  $effect(() => {
    for (const overlay of edit?.overlays ?? []) {
      if (overlay.content.kind !== 'image' || asked.has(overlay.content.file)) continue
      const file = overlay.content.file
      asked.add(file)
      loadOverlayImage(file).catch((e) => (actionError = refusal(t('editor.overlay.error.read', { file }), e)))
    }
  })

  async function addLogo(): Promise<void> {
    const added = await overlayImageAdd()
    if (!added || !edit) return
    const image = await loadImage(added.data_url)
    images = new Map(images).set(added.file, image)
    asked.add(added.file)
    const next = addOverlay(edit, newImage(added.file))
    if (next === edit) return
    commit(next)
    overlayChosen = next.overlays.length - 1
  }

  function placeOverlay(index: number, overlay: Overlay, merge?: string): void {
    if (edit) commit(replaceOverlay(edit, index, overlay), merge)
  }

  // Reset, export.

  async function resetAll(): Promise<void> {
    if (!edit) return
    actionError = null
    try {
      await flush()
      const raw = await imageEditorReset(id)
      if (gone || !edit) return
      // Kept in the history: Undo brings the settings back.
      history.push(raw)
      travel(raw)
      saveError = null
    } catch (e) {
      actionError = refusal(t('editor.error.reset'), e)
    }
  }

  function exportCopy(): void {
    if (!edit || exporting) return
    const state = edit
    const over = replacing
    const run = () => imageEditorExport(id, state, over)
    // With overlays, their layer is drawn at the size of the copy and
    // sent first; drawn again if the app finds it stale (`overlay_size`).
    const work =
      state.overlays.length === 0
        ? run()
        : withLayer({
            size: async () => ({ ...outputSize(state), has_video: true }),
            draw: (width, height) => imagedLayer(state.overlays, width, height, loadOverlayImage, () => overlayEnv),
            put: editorOverlayPut,
            run,
          })
    void followExport(trackImageExport(id, work))
  }

  /// Shows the export `work` of this screenshot to its end: started here,
  /// or by the page this one took the place of (« Edit » again meanwhile).
  async function followExport(work: Promise<ImageExport>): Promise<void> {
    exporting = true
    actionError = null
    written = null
    try {
      const copy = await work
      if (gone) return
      const item = typeof copy === 'string' ? null : copy
      // The media itself: the copy took its place, to be loaded again.
      const replaced = item?.id === id
      if (replaced) await reopen()
      if (gone) return
      written = { item, path: typeof copy === 'string' ? copy : copy.path, replaced }
    } catch (e) {
      if (gone) return
      const code = errorCode(e)
      // Its session may be closed.
      if (code === NOT_REPLACED) await reopen()
      actionError =
        code === IMAGE_TOO_LARGE || code === NOT_REPLACED ? errorText(e) : refusal(t('image_editor.error.export'), e)
    } finally {
      exporting = false
    }
  }

  /// Loads the screenshot: when the page opens, and once it was replaced by
  /// its export (the settings saved are then those of the new file).
  async function open(): Promise<void> {
    try {
      const loaded = await imageEditorLoad(id)
      if (gone) return
      view = loaded
      looks = loaded.looks
      edit = loaded.state
      history.reset(loaded.state)
      syncHistory()
      onname(loaded.name)
    } catch (e) {
      // Another media was asked meanwhile: its load is the one that counts.
      if (gone || errorCode(e) === EDITOR_OVERTAKEN) return
      view = null
      loadError = errorText(e)
    }
  }

  async function reopen(): Promise<void> {
    await flush()
    if (gone) return
    lastStep = null
    draft = null
    blurring = false
    replace = false
    overlayChosen = null
    previewUrl = null
    queue.forget()
    await open()
    saveError = null
  }

  const fileName = (path: string) => path.slice(Math.max(path.lastIndexOf('\\'), path.lastIndexOf('/')) + 1)

  // Keyboard: Undo / Redo; Escape leaves « Crop… » and « Blur a zone ».

  function onKey(event: KeyboardEvent): void {
    if (event.defaultPrevented || !edit) return
    if (document.querySelector('dialog:modal')) return
    if ((draft || blurring) && event.key === 'Escape') {
      event.preventDefault()
      draft = null
      blurring = false
      return
    }
    const command = editorKey(event)
    if (command !== 'undo' && command !== 'redo') return
    event.preventDefault()
    if (command === 'undo') undo()
    else redo()
  }

  onMount(() => {
    const going = imageExportOf<ImageExport>(id)
    if (going) void followExport(going)
    void open()
    const leave = () => void flush()
    window.addEventListener('pagehide', leave)
    return () => {
      gone = true
      queue.dispose()
      window.removeEventListener('pagehide', leave)
      // The last change saved before the page closes the session: by then
      // the page no longer reaches this component (`bind:this` is cleared).
      saveBeforeLeave(saves, leaving)
    }
  })
</script>

<svelte:window onkeydown={onKey} />

{#if view && edit}
  {@const shown = view}
  {@const state = edit}
  <div class="body" data-part="image-editor">
    <ImageToolbar
      cropping={draft !== null}
      {blurring}
      {ratio}
      {canUndo}
      {canRedo}
      {lookOpen}
      {overlayOpen}
      oncrop={openCrop}
      onratio={chooseRatio}
      onwhole={() => {
        ratio = null
        draft = wholeRect()
      }}
      oncropcancel={() => (draft = null)}
      oncropapply={applyCrop}
      onblur={() => {
        draft = null
        blurring = !blurring
      }}
      onundo={undo}
      onredo={redo}
      onreset={() => void resetAll()}
      {onclose}
      onlook={() => {
        lookOpen = !lookOpen
        if (lookOpen) {
          overlayOpen = false
          void readLooks()
        }
      }}
      onoverlay={() => {
        overlayOpen = !overlayOpen
        if (overlayOpen) lookOpen = false
      }}
    />

    {#if notices.length > 0}<div class="notices" data-part="editor-notices"><Notices {notices} /></div>{/if}

    <div class="view" data-part="editor-view">
      <div class="stage" data-part="image-stage" bind:clientWidth={stageWidth} bind:clientHeight={stageHeight}>
        {#if box.width > 0}
          <div class="pic" data-part="image-frame" style:width="{box.width}px" style:height="{box.height}px">
            {#if whole}
              <img data-part="image-picture" src={shown.url} alt={shown.name} width={box.width} height={box.height} draggable="false" />
              {#if draft}
                <div class="layer" data-part="image-layer">
                  <FrameOverlay
                    width={box.width}
                    height={box.height}
                    format={{ kind: 'original', crop: state.crop }}
                    source={{ width: shown.width, height: shown.height }}
                    {draft}
                    {ratio}
                    oncenter={() => {}}
                    ondraft={(crop) => (draft = crop)}
                  />
                </div>
              {:else}
                <div class="layer" data-part="image-layer">
                  <BlurZones
                    width={box.width}
                    height={box.height}
                    source={{ width: shown.width, height: shown.height }}
                    zones={state.blurs}
                    crop={state.crop}
                    full={!canBlur(state)}
                    onadd={(zone) => edit && commit(addBlur(edit, zone))}
                    onremove={(i) => edit && commit(removeBlur(edit, i))}
                  />
                </div>
              {/if}
            {:else}
              {#if previewUrl}
                <img data-part="image-picture" src={previewUrl} alt={shown.name} width={box.width} height={box.height} draggable="false" />
              {/if}
              {#if state.overlays.length > 0}
                <div class="layer" data-part="image-layer">
                  <OverlayLayer
                    frame={{ x: 0, y: 0, w: box.width, h: box.height }}
                    overlays={state.overlays}
                    env={overlayEnv}
                    selected={chosenOverlay}
                    onselect={(i) => {
                      overlayChosen = i
                      overlayOpen = true
                      lookOpen = false
                    }}
                    onplace={placeOverlay}
                  />
                </div>
              {/if}
            {/if}
          </div>
        {/if}
        {#if !whole && (previewing || !previewUrl)}
          <span class="tag" data-part="image-tag" role="status">{t('image_editor.previewing')}</span>
        {/if}
      </div>
      {#if lookOpen}
        <LookPanel
          values={state.look}
          lookName={state.look_name}
          {looks}
          onchange={(values, name, merge) => edit && commit(setImageLook(edit, values, name), merge)}
          onsave={saveLook}
          onimport={importLook}
          ondelete={deleteLook}
          leftOut={looksLeftOut}
          ondeletefile={deleteLookFile}
        />
      {/if}
      {#if overlayOpen}
        <OverlayPanel
          edit={state}
          selected={chosenOverlay}
          onselect={(i) => (overlayChosen = i)}
          oncommit={(next, merge) => commit(next, merge)}
          onaddlogo={addLogo}
        />
      {/if}
    </div>

    <div class="bar" data-part="image-export-bar">
      <span class="lbl-sm" data-part="image-export-label" id="image-size-t">{t('image_editor.size')}</span>
      <Select
        class="sm"
        labelledby="image-size-t"
        value={state.scale}
        options={IMAGE_SCALES}
        onchange={(scale) => edit && commit(setScale(edit, scale))}
      />
      <span class="lbl-sm" data-part="image-export-label" id="image-format-t">{t('image_editor.format')}</span>
      <Select
        class="sm"
        labelledby="image-format-t"
        value={state.output}
        options={IMAGE_OUTPUTS}
        onchange={(output) => edit && commit(setOutput(edit, output))}
      />
      {#if size}
        <span class="dim" data-part="image-output-size" class:bad={large}>
          {large ? t('image_editor.too_large', { max: maxSide(state.output) }) : t('image_editor.output', size)}
        </span>
      {/if}
      <span class="grow"></span>
      {#if written}
        {@const copy = written}
        <span class="done" data-part="image-export-done" role="status"><b>{copy.replaced ? t('editor.status.replaced') : t('image_editor.export.done')}</b>{t('common.colon')}{fileName(copy.path)}</span>
        {#if copy.item}
          {@const item = copy.item}
          <button class="btn sm ghost" onclick={() => libraryShow(item.id).catch((e) => (actionError = errorText(e)))}>
            {t('shares.show_in_library')}
          </button>
        {:else}
          <button class="btn sm ghost" onclick={() => libraryRevealPath(copy.path).catch((e) => (actionError = errorText(e)))}>
            {t('library.action.reveal')}
          </button>
        {/if}
      {/if}
      <label class="lbl-sm replace" data-part="image-export-label" title={t('image_editor.export.replace_note')}>
        {t('editor.export.replace')}
        <input
          type="checkbox"
          role="switch"
          class="tg"
          data-part="toggle"
          disabled={!replaceable || exporting}
          bind:checked={() => replacing, (on) => (replace = on)}
        />
      </label>
      <button class="btn sm pri" data-part="image-export-button" disabled={exporting || large} onclick={() => void exportCopy()}>
        <Icon name="check" size={14} />{exporting ? t('image_editor.exporting') : replacing ? t('editor.export.replace_go') : t('image_editor.export')}
      </button>
    </div>
  </div>
{:else}
  <div class="empty" class:opening={!loadError} data-part="image-editor-empty">
    {#if loadError}
      <p class="error" role="alert">{loadError}</p>
    {:else}
      <Opening opened={openedAs(id) ?? { kind: 'screenshot', picture: '' }} label={t('image_editor.loading')} />
    {/if}
  </div>
{/if}

<style>
  /* The picture and the layers over it, placed in the box the script
     sizes. */
  @layer base {
    .stage {
      position: relative !important;
    }

    .pic {
      position: relative !important;
    }

    .pic img {
      position: absolute !important;
      inset: 0 !important;
      user-select: none !important;
    }

    .layer {
      position: absolute !important;
      inset: 0 !important;
    }

    .tag {
      pointer-events: none !important;
    }
  }

  @layer windows11 {
    .body {
      flex: 1;
      min-height: 0;
      display: flex;
      flex-direction: column;
      padding: 0 14px 14px;
    }

    .notices {
      display: flex;
      flex-direction: column;
      gap: 6px;
      margin-bottom: 10px;
    }

    .view {
      flex: 1;
      min-height: 0;
      display: flex;
      gap: 10px;
    }

    .stage {
      flex: 1;
      min-width: 0;
      min-height: 0;
      border-radius: 7px;
      overflow: hidden;
      background: var(--stage);
      color: var(--on-stage);
      display: grid;
      place-items: center;
    }

    .pic img {
      width: 100%;
      height: 100%;
      object-fit: contain;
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
    }

    .bar {
      display: flex;
      align-items: center;
      flex-wrap: wrap;
      gap: 8px;
      padding: 10px 0 0;
      flex: none;
    }

    .bar :global(.sel.sm) {
      height: 28px;
      font-size: 12.5px;
    }

    .lbl-sm {
      font-size: 12.5px;
      color: var(--mut);
    }

    .replace {
      display: flex;
      align-items: center;
      gap: 8px;
    }

    .dim {
      font-size: 12px;
      color: var(--dim);
      white-space: nowrap;
    }

    .dim.bad {
      color: var(--danger);
    }

    .done {
      font-size: 12.5px;
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
      min-width: 0;
    }

    .grow {
      flex: 1;
    }

    .btn.sm {
      height: 28px;
      padding: 0 10px;
      gap: 6px;
      font-size: 12.5px;
    }

    .empty {
      flex: 1;
      padding: 24px 28px;
      background: var(--main);
    }

    /* The scene of the wait takes the room of the editor. */
    .empty.opening {
      min-height: 0;
      display: flex;
      padding: 0 14px 14px;
    }

    .error {
      color: var(--danger);
    }
  }
</style>
