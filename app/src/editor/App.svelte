<script lang="ts">
  import { onMount, untrack } from 'svelte'

  import {
    editorExport,
    editorExportCancel,
    editorDeletePreset,
    editorImportPreset,
    editorLeave,
    EDITOR_IMAGE,
    EDITOR_OVERTAKEN,
    editorLoad,
    editorOverlayPut,
    editorPauseBuffer,
    editorPending,
    editorPlan,
    editorReset,
    editorSave,
    editorSavePreset,
    editorShare,
    errorCode,
    errorText,
    libraryRevealPath,
    libraryShow,
    lookDelete,
    lookFileDelete,
    lookImport,
    looksList,
    lookSave,
    openPage,
    overlayImageAdd,
    overlayImageRead,
    onEditorExport,
    onEditorLoad,
    onShareChanged,
    shareAcceptPublic,
    shareCancel,
    sharesList,
    type Unlisten,
  } from '../lib/api'
  import ImageEditor from '../image-editor/ImageEditor.svelte'
  import ConfirmPublic from '../library/ConfirmPublic.svelte'
  import { requestShare } from '../library/share'
  import Icon from '../lib/Icon.svelte'
  import { formatNumber, t } from '../lib/i18n.svelte'
  import Opening from './Opening.svelte'
  import { openedAs, type Opened } from './opening'
  import Notices, { type Notice } from '../lib/Notices.svelte'
  import Select from '../lib/Select.svelte'
  import type {
    EditFormat,
    EditorView,
    EditState,
    ExportEvent,
    ExportPlan,
    FormatKind,
    LookValues,
    LookLeftOut,
    LookView,
    Overlay,
    Preset,
    PresetFile,
    Rect,
    ShareItem,
  } from '../lib/types'
  import {
    History,
    effectiveGains,
    keptRanges,
    pieceAt,
    pieces,
    setEnd,
    setFormat,
    setGain,
    setLook,
    setPreset,
    setQuality,
    setSpeed,
    setStart,
    speedOf,
    speedPieceAt,
    SPEEDS,
    speedSpans,
    speedText,
    splitAt,
    toggleRemoved,
    type GainTrack,
  } from './edit'
  import ExportPanel from './ExportPanel.svelte'
  import ExportStatus from './ExportStatus.svelte'
  import { ExportEvents, extension, followShare, refusal, sameCuts, shareAnswer, shareOffer } from './exporting'
  import { aspectCrop, cropOrNull, verticalFrame } from './frame'
  import FrameOverlay from './FrameOverlay.svelte'
  import { editorKey, REPEATED } from './keys'
  import FadeSelect from './FadeSelect.svelte'
  import Lanes from './Lanes.svelte'
  import { cssPreview, isNeutral, lookGone, sameValues, withoutLookName } from './look'
  import LookPanel from './LookPanel.svelte'
  import { leaving } from './leaving'
  import { fixFrame, frameAt, keyAt, placeKey, removeKey } from './moves'
  import OverlayLayer from './OverlayLayer.svelte'
  import OverlayPanel from './OverlayPanel.svelte'
  import {
    addOverlay,
    captureDate,
    imagedLayer,
    loadImage,
    newImage,
    outputFrame,
    whileSliding,
    replaceOverlay,
    withLayer,
    type OverlayEnv,
  } from './overlays'
  import { Player } from './player'
  import Preview from './Preview.svelte'
  import Timeline from './Timeline.svelte'
  import { formatClock, lengthChange, outputMsIn, planRanges, totalMs } from './timeline'
  import Toolbar from './Toolbar.svelte'
  import { MIN_SPAN_MS, reveal, stepFrames, whole as wholeClip, ZOOM_STEP, zoomBy, zoomOf, type Shown } from './zoom'

  // The editor page (mockup B): the tools, the preview, the play bar, the
  // timeline, the tracks. The edit lives here: every change made (end of a
  // drag, a click) goes through `commit`, which keeps it for Annuler /
  // Rétablir and saves it (`editor_save`, in order). The steps of one arrow
  // key (a handle, a volume, the vertical frame) make one change, saved a
  // little after the last one; anything leaving the clip saves it first.

  /// Steps of the same key closer than this make one change.
  const MERGE_MS = 1000
  /// A series of steps is saved this long after the last one.
  const SAVE_SOON_MS = 400

  let view = $state.raw<EditorView | null>(null)
  let edit = $state.raw<EditState | null>(null)
  /// The presets of the view, then as « Importer… » reads them again (the
  /// view itself stays: the preview is keyed on it).
  let presets = $state.raw<Preset[]>([])
  let error = $state<string | null>(null)
  let loading = $state(false)
  /// What is known of the media being loaded (`Opening.svelte`).
  let opened = $state.raw<Opened | null>(null)
  /// The last clip asked: an older load that ends later is ignored.
  let wanted: number | null = null
  /// The page is gone: a load ending later builds nothing.
  let gone = false
  /// The screenshot shown in the screenshot editor (instead of a clip), its
  /// name once loaded, and the editor itself (its last change is saved
  /// before another media or page).
  let shot = $state<number | null>(null)
  let shotName = $state<string | null>(null)
  /// Counts the screenshots loaded: « Éditer » again on the one shown mounts
  /// its editor again (the file may have changed on disk).
  let shotLoads = $state(0)
  let imageEditor = $state<ImageEditor>()

  const history = new History<EditState | null>(null)
  let canUndo = $state(false)
  let canRedo = $state(false)

  let player = $state.raw<Player | null>(null)
  let position = $state(0)
  let playing = $state(false)
  /// The part of the clip the timeline shows; `null`: all of it.
  let zoom = $state.raw<Shown | null>(null)
  /// The piece selected on the timeline, by its start (an index would move
  /// with a new cut before it).
  let selectedFrom = $state<number | null>(null)
  /// The plan of the core (fast mode: the cuts moved to keyframes), and the
  /// edit it was made for: after a change it is stale until the next one.
  let plan = $state.raw<ExportPlan | null>(null)
  let planFor = $state.raw<EditState | null>(null)
  let planError = $state<string | null>(null)
  let saveError = $state<string | null>(null)
  let actionError = $state<string | null>(null)
  let refused = $state<string | null>(null)
  /// The output of the settings, while it is not there.
  let outputMissing = $state<string | null>(null)
  let saving: Promise<void> = Promise.resolve()
  /// The series of steps going on, and its save to come.
  let lastStep: { key: string; at: number } | null = null
  let pending: { id: number; state: EditState; timer: ReturnType<typeof setTimeout> } | null = null

  /// « Rogner… » open: the crop being drawn, and its proportions.
  let draft = $state.raw<Rect | null>(null)
  /// The centre of the vertical frame while it is dragged (not given yet).
  let slidingCenter = $state<number | null>(null)
  let ratio = $state<number | null>(null)
  /// The last crop and vertical frame of this clip, found again when the
  /// format comes back.
  let memory: { crop: Rect | null; center: number } = { crop: null, center: 0.5 }

  let exportOpen = $state(false)
  let exportButton: HTMLButtonElement | null = null
  let exportEvent = $state.raw<ExportEvent | null>(null)
  /// The name of the copy this window started.
  let exportName = $state<string | null>(null)
  const exportEvents = new ExportEvents()
  /// The share of the copy exported (`share-changed`), what « Partager »
  /// said when nothing was sent, and the « fichier public » dialog open.
  let share = $state.raw<ShareItem | null>(null)
  let shareInfo = $state<string | null>(null)
  let sharing = $state(false)
  let confirming = $state<{ name: string; answer: (yes: boolean) => void } | null>(null)

  /// The look panel shown, the looks to choose (built-in first), and the
  /// values of a slider being moved (the preview follows before the change).
  let lookOpen = $state(false)
  let looks = $state.raw<LookView[]>([])
  /// The files of the looks folder that are no look.
  let looksLeftOut = $state.raw<LookLeftOut[]>([])
  let liveLook = $state.raw<LookValues | null>(null)

  /// The overlays panel shown (instead of the look panel), the overlay
  /// chosen, and the overlay images loaded, by file name.
  let overlayOpen = $state(false)
  let overlayChosen = $state<number | null>(null)
  let images = $state.raw(new Map<string, HTMLImageElement>())
  /// The images asked for already (loaded or not).
  const asked = new Set<string>()
  /// What the overlays are drawn with: the game and day of the capture.
  let overlayEnv = $derived<OverlayEnv>({
    game: view?.item.game ?? '',
    date: captureDate(view?.item.taken_at ?? ''),
    images,
  })
  let chosenOverlay = $derived(overlayChosen !== null && edit && overlayChosen < edit.overlays.length ? overlayChosen : null)

  /// The tracks the player plays (never « Jeu + Voix + Micro »).
  let tracks = $derived(view?.tracks.filter((t) => t.track !== 'gvm') ?? [])
  let present = $derived(tracks.map((t) => t.track))
  /// The plan of the edit as it is (the export panel), and one that cuts the
  /// clip the same way (the timeline: a change of sound does not redraw it).
  let currentPlan = $derived(plan && planFor === edit ? plan : null)
  let cutPlan = $derived(plan && sameCuts(planFor, edit) ? plan : null)
  /// Fast mode shows what the core will write; meanwhile, the cuts asked.
  let fastPlan = $derived(edit?.quality === 'fast' && cutPlan?.quality === 'fast' ? cutPlan : null)
  let ranges = $derived(fastPlan ? planRanges(fastPlan.segments_us) : edit ? keptRanges(edit) : [])
  let part = $derived(zoom ?? wholeClip(view?.duration_ms ?? 0))
  let zoomed = $derived(zoomOf(part, view?.duration_ms ?? 0))
  let busy = $derived(exportEvent?.phase === 'waiting' || exportEvent?.phase === 'running')
  /// The pieces played faster or slower: the length of the copy follows.
  let spans = $derived(edit ? speedSpans(edit) : [])
  let total = $derived(totalMs(ranges, spans))
  /// What made the copy shorter or longer than the clip, said after the total.
  let changed = $derived(view ? lengthChange(ranges, spans, view.duration_ms) : null)
  /// The look as the preview shows it, and whether it changes anything.
  let shownLook = $derived(liveLook ?? edit?.look ?? null)
  let lookCss = $derived(shownLook ? cssPreview(shownLook) : undefined)
  let looked = $derived(!!shownLook && !isNeutral(shownLook))
  /// The kept piece under the playhead (its speed is set in the play bar;
  /// none on a removed piece).
  let headFrom = $derived(edit ? speedPieceAt(edit, position) : null)
  /// The format with its vertical frame where it is at the playhead.
  let shownFormat = $derived(edit ? frameAt(edit, position) : null)
  /// The vertical frame can move (a clip narrower than 9:16 leaves it no
  /// room), the positions it goes through, and the one under the playhead.
  let movable = $derived(
    !!view && edit?.format.kind === 'vertical_crop' && verticalFrame(0.5, view.width, view.height).w < view.width - 1,
  )
  let frameKeys = $derived(movable && edit ? edit.frame_keys : [])
  let frameKey = $derived(movable && edit ? keyAt(edit, position) : null)
  let speeds = $derived(SPEEDS.map((value) => ({ value, label: speedText(value) })))
  let selected = $derived.by(() => {
    const i = edit && selectedFrom !== null ? pieces(edit).findIndex((p) => p.from === selectedFrom) : -1
    return i >= 0 ? i : null
  })
  let piece = $derived(edit && selected !== null ? pieces(edit)[selected] : null)
  /// « Retirer ce passage » or « Rétablir ce passage » (Annuler brings it
  /// back either way).
  let pieceAction = $derived(piece?.removed ? t('editor.piece.restore') : t('editor.piece.remove'))
  let notices = $derived.by(() => {
    const list: Notice[] = []
    if (error && view) {
      list.push({
        key: 'load',
        tone: 'danger',
        title: t('editor.error.load'),
        detail: error,
        dismiss: () => (error = null),
      })
    }
    if (view?.warning) list.push({ key: 'warning', tone: 'info', text: view.warning })
    if (saveError) {
      list.push({
        key: 'save',
        tone: 'danger',
        title: t('editor.error.save'),
        detail: saveError,
        dismiss: () => (saveError = null),
      })
    }
    if (actionError) {
      list.push({ key: 'action', tone: 'danger', text: actionError, dismiss: () => (actionError = null) })
    }
    if (refused) list.push({ key: 'refused', tone: 'info', text: refused, dismiss: () => (refused = null) })
    if (outputMissing && view) {
      list.push({
        key: 'output',
        tone: 'info',
        text: t('editor.sound.output_missing', { name: outputMissing }),
        dismiss: () => (outputMissing = null),
      })
    }
    return list
  })

  $effect(() => {
    player?.setRanges(ranges)
  })

  $effect(() => {
    player?.setSpeeds(spans)
  })

  $effect(() => {
    if (player && edit) player.setGains(effectiveGains(edit.audio, present))
  })

  /// The preset an export of `state` uses: its own while it exists (its
  /// file may be gone), else the built-in one of its format.
  function presetOf(state: EditState): string {
    const kind = state.format.kind
    const own = presets.find((p) => p.name === state.preset && p.format === kind)
    return own?.name ?? presets.find((p) => p.format === kind)?.name ?? 'Original'
  }

  /// « Importer… » of the export panel: the presets read again (the picker
  /// cancelled: the same). Rejects with the reason.
  async function importPreset(): Promise<void> {
    presets = await editorImportPreset()
  }

  /// « Save as a preset… »: saved, then chosen. Rejects with the reason.
  async function savePreset(file: PresetFile): Promise<void> {
    presets = await editorSavePreset(file)
    if (edit?.format.kind === file.format) commit(setPreset(edit, file.name))
  }

  /// One of the user's, to the Recycle Bin: an edit that chose it goes back
  /// to the built-in one (`presetOf`).
  async function deletePreset(name: string): Promise<void> {
    presets = await editorDeletePreset(name)
  }

  /// `factor` times closer, around the playhead (when it is in sight).
  function zoomIn(factor: number): void {
    if (!view) return
    const seen = position >= part.from && position <= part.to
    zoom = zoomBy(part, view.duration_ms, factor, seen ? position : (part.from + part.to) / 2)
  }

  // Zoomed, the timeline follows the playhead when it leaves.
  $effect(() => {
    const at = position
    untrack(() => {
      if (zoom && view) zoom = reveal(zoom, view.duration_ms, at)
    })
  })

  // The plan follows the edit (a little after the last change).
  $effect(() => {
    const id = view?.item.id
    const state = edit
    if (id === undefined || !state || !view) return
    const preset = presetOf(state)
    const timer = setTimeout(() => {
      editorPlan(id, state, preset)
        .then((p) => {
          if (edit !== state) return
          plan = p
          planFor = state
          planError = null
        })
        .catch((e) => {
          if (edit !== state) return
          plan = null
          planFor = state
          planError = String(e)
        })
    }, 150)
    return () => clearTimeout(timer)
  })

  function syncHistory(): void {
    canUndo = history.canUndo
    canRedo = history.canRedo
  }

  function queueSave(id: number, state: EditState): void {
    saving = saving.then(() =>
      editorSave(id, state).then(
        () => {
          if (view?.item.id === id) saveError = null
        },
        (e) => {
          if (view?.item.id === id) saveError = String(e)
        },
      ),
    )
  }

  /// Saves `state` now (a later state replaces a save to come).
  function save(state: EditState): void {
    const id = view?.item.id
    if (id === undefined) return
    if (pending) clearTimeout(pending.timer)
    pending = null
    queueSave(id, state)
  }

  /// Saves `state` once the steps stop.
  function saveSoon(state: EditState): void {
    const id = view?.item.id
    if (id === undefined) return
    if (pending) clearTimeout(pending.timer)
    pending = { id, state, timer: setTimeout(flushSave, SAVE_SOON_MS) }
  }

  /// The save to come sent now; resolves once every save is answered
  /// (`editor_save` refuses a clip that is no longer loaded).
  function flushSave(): Promise<void> {
    if (pending) {
      const { id, state, timer } = pending
      clearTimeout(timer)
      pending = null
      queueSave(id, state)
    }
    const image = imageEditor?.flush() ?? Promise.resolve()
    return Promise.all([saving, image]).then(() => {})
  }

  /// A change made: kept for Annuler / Rétablir, saved. `next === edit`
  /// (a change the model refused) does nothing. `merge`: the steps of one
  /// key (`start`, `gain-voice`…) close together make one change.
  export function commit(next: EditState, merge?: string): void {
    if (!edit || next === edit) return
    const now = Date.now()
    if (merge && lastStep?.key === merge && now - lastStep.at < MERGE_MS && history.canUndo) history.replace(next)
    else history.push(next)
    lastStep = merge ? { key: merge, at: now } : null
    edit = next
    refused = null
    syncHistory()
    if (merge) saveSoon(next)
    else save(next)
  }

  export function undo(): void {
    if (!history.canUndo) return
    edit = history.undo()
    afterTravel()
  }

  export function redo(): void {
    if (!history.canRedo) return
    edit = history.redo()
    afterTravel()
  }

  function afterTravel(): void {
    lastStep = null
    draft = null
    syncHistory()
    if (edit) {
      remember(edit.format)
      save(edit)
    }
  }


  /// A change of the cuts: made, or said refused when the model kept the
  /// state although something was asked (less than 100 ms would stay).
  function cutChange(next: EditState, asked: boolean, merge?: string): void {
    if (next !== edit) commit(next, merge)
    else if (asked) refused = t('editor.too_short')
  }

  /// « Début ici », a handle: gives the start kept.
  function moveStart(ms: number, merge?: string): number {
    if (edit) cutChange(setStart(edit, ms), Math.round(ms) !== edit.start_ms, merge)
    return edit?.start_ms ?? ms
  }

  function moveEnd(ms: number, merge?: string): number {
    if (edit) cutChange(setEnd(edit, ms), Math.round(ms) !== edit.end_ms, merge)
    return edit?.end_ms ?? ms
  }

  function toggle(piece: number): void {
    if (edit) cutChange(toggleRemoved(edit, piece), true)
  }

  function live(track: GainTrack, gain: number): void {
    if (player && edit) player.setGains(effectiveGains(setGain(edit, track, gain).audio, present))
  }

  // Format and crop.

  function remember(format: EditFormat): void {
    if (format.kind === 'original') memory.crop = format.crop
    if (format.kind === 'vertical_crop') memory.center = format.center_x
  }

  function chooseFormat(kind: FormatKind): void {
    if (!edit) return
    remember(edit.format)
    const format: EditFormat =
      kind === 'original'
        ? { kind, crop: memory.crop }
        : kind === 'vertical_crop'
          ? { kind, center_x: memory.center }
          : { kind }
    commit(setFormat(edit, format))
  }

  function moveFrame(center: number, merge?: string): void {
    if (!edit) return
    // A frame that moves: where it is put is its position at this moment.
    // The clip waits there: arrows held while it plays would leave a trail.
    if (frameKeys.length > 0) {
      holdHere()
      return commit(placeKey(edit, position, center), merge)
    }
    memory.center = center
    commit(setFormat(edit, { kind: 'vertical_crop', center_x: center }), merge)
  }

  /// Stops the clip on the very picture shown: a pause alone lets it run a
  /// little further, off the position being set.
  function holdHere(): void {
    if (!player?.playing) return
    player.pause()
    player.seek(position)
  }

  /// The vertical frame is being dragged: a frame that moves is held on the
  /// picture it is placed for.
  function slideFrame(center: number | null): void {
    if (center !== null && slidingCenter === null && frameKeys.length > 0) holdHere()
    slidingCenter = center
  }

  /// « Ajouter une position » (the frame as it is at the playhead), or
  /// « Retirer la position » on one.
  function toggleFrameKey(): void {
    if (!edit || shownFormat?.kind !== 'vertical_crop') return
    commit(frameKey ? removeKey(edit, frameKey.at_ms) : placeKey(edit, position, shownFormat.center_x))
    remember(edit.format)
  }

  /// « Cadre fixe »: the frame stands still where it is.
  function holdFrame(): void {
    if (!edit) return
    commit(fixFrame(edit, position))
    remember(edit.format)
  }

  const whole = (): Rect => ({ x: 0, y: 0, w: view?.width ?? 0, h: view?.height ?? 0 })

  function openCrop(): void {
    if (!edit || edit.format.kind !== 'original') return
    ratio = null
    draft = edit.format.crop ?? whole()
  }

  function chooseRatio(r: number | null): void {
    ratio = r
    if (r && draft) draft = aspectCrop(draft, r)
  }

  function applyCrop(): void {
    if (!edit || !view || !draft) return
    // The whole image is no crop: the fast export stays possible.
    const crop = cropOrNull(draft, view.width, view.height)
    draft = null
    memory.crop = crop
    commit(setFormat(edit, { kind: 'original', crop }))
  }

  // Looks.

  /// The looks read again (on opening the panel, after a change of them).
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
        save(present)
      }
    } catch (e) {
      actionError = refusal(t('editor.look.error.list'), e)
    }
  }

  /// « Enregistrer comme look… »: the sliders as they are, under `name`,
  /// then chosen. Rejects with the reason (shown by the panel).
  async function saveLook(name: string): Promise<void> {
    if (!edit) return
    const values = edit.look
    const saved = await lookSave(name, values)
    await readLooks()
    if (edit && sameValues(edit.look, values)) commit(setLook(edit, values, saved.name))
  }

  /// « Importer… »: a `.toml` look added to the list (cancelled: nothing).
  async function importLook(): Promise<void> {
    if (await lookImport()) await readLooks()
  }

  async function deleteLook(name: string): Promise<void> {
    await lookDelete(name)
    await readLooks()
  }

  /// A file left out of the looks, deleted by its file name.
  async function deleteLookFile(file: string): Promise<void> {
    await lookFileDelete(file)
    await readLooks()
  }

  // Overlays.

  /// The image `file` of the overlays folder, loaded once (a failure is
  /// tried again at the next call). Rejects when it cannot be read.
  async function loadOverlayImage(file: string): Promise<HTMLImageElement> {
    const have = images.get(file)
    if (have) return have
    const image = await loadImage(await overlayImageRead(file))
    images = new Map(images).set(file, image)
    return image
  }

  /// `loadOverlayImage` for the preview: a failure is said, the overlay
  /// stays marked in its place.
  async function overlayImage(file: string): Promise<void> {
    try {
      await loadOverlayImage(file)
    } catch (e) {
      actionError = refusal(t('editor.overlay.error.read', { file }), e)
    }
  }

  // The images of the overlays of the edit (a clip loaded, Annuler), each
  // asked once.
  $effect(() => {
    for (const overlay of edit?.overlays ?? []) {
      if (overlay.content.kind !== 'image' || asked.has(overlay.content.file)) continue
      asked.add(overlay.content.file)
      void overlayImage(overlay.content.file)
    }
  })

  /// « Logo… »: a PNG chosen, copied among the overlay images, added on
  /// top. Rejects with the reason (shown by the panel).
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

  /// The overlays of `state` drawn at `width` × `height`, every image
  /// loaded first; an image that cannot be read refuses the export (the
  /// export panel says which), never a copy without it.
  function overlayLayer(state: EditState, width: number, height: number): Promise<Uint8Array | null> {
    return imagedLayer(state.overlays, width, height, loadOverlayImage, () => overlayEnv)
  }

  // Tout réinitialiser, Fermer.

  async function resetAll(): Promise<void> {
    if (!view || !edit) return
    const id = view.item.id
    actionError = null
    try {
      await flushSave()
      const raw = await editorReset(id)
      if (view?.item.id !== id || !edit) return
      // Kept in the history: « Annuler » brings the settings back (and
      // saves them again).
      history.push(raw)
      edit = raw
      lastStep = null
      draft = null
      memory = { crop: null, center: 0.5 }
      remember(raw.format)
      selectedFrom = null
      refused = null
      saveError = null
      syncHistory()
    } catch (e) {
      actionError = refusal(t('editor.error.reset'), e)
    }
  }

  /// « Fermer »: back to the library. Leaving the page saves the last
  /// change and closes the session (`onMount`).
  function close(): void {
    openPage('library').catch((e) => (actionError = refusal(t('editor.error.library'), e)))
  }

  // Export.

  function toggleExport(button: HTMLButtonElement): void {
    exportButton = button
    exportOpen = !exportOpen
  }

  function closeExport(): void {
    exportOpen = false
    exportButton?.focus()
  }

  async function startExport(name: string, replace: boolean): Promise<void> {
    if (!view || !edit) return
    const id = view.item.id
    const mark = exportEvents.mark()
    // The name the copy is to have, not the one typed: cleaned, and
    // ` (2)`… when taken. The extension is read before the await: the edit
    // may change while the export is asked.
    const ext = extension(edit.container)
    const state = edit
    const preset = presetOf(state)
    const run = () => editorExport(id, state, preset, name, replace)
    // With overlays, their layer is drawn at the size of the copy and sent
    // first; drawn again if the app finds it stale (`overlay_size`).
    const copy =
      state.overlays.length === 0
        ? await run()
        : await withLayer({
            size: () => editorPlan(id, state, preset),
            draw: (width, height) => overlayLayer(state, width, height),
            put: editorOverlayPut,
            run,
          })
    exportName = `${copy}.${ext}`
    exportOpen = false
    // Shown at once, until the first event of the app; never over an event
    // that came before the answer (a quick `done` or `failed`).
    if (exportEvents.quietSince(mark)) exportEvent = { media_id: id, phase: 'running', progress: 0, path: null, copy_id: null, error: null, replaced: false }
    exportButton?.focus()
  }

  function cancelExport(): void {
    editorExportCancel().catch((e) => (actionError = refusal(t('editor.error.export_cancel'), e)))
  }

  // Sharing the copy exported.

  /// The « fichier public » dialog: answered once (`true`: share).
  function confirmPublic(name: string): Promise<boolean> {
    return new Promise((resolve) => {
      confirming = {
        name,
        answer: (yes) => {
          if (!confirming) return
          confirming = null
          resolve(yes)
        },
      }
    })
  }

  /// « Partager » the copy `copyId` as exported, to the destination of its
  /// profile. The core says when a ShareX host must be accepted first: the
  /// dialog asks, and the share is asked again once accepted.
  async function shareCopy(copyId: number): Promise<void> {
    sharing = true
    shareInfo = null
    try {
      const result = await requestShare(copyId, null, {
        start: (id) => editorShare(id),
        acceptPublic: shareAcceptPublic,
        confirmPublic,
      })
      shareInfo = shareAnswer(result)
      // Its destination is not configured: the share settings open.
      if (result?.kind === 'needs_setup') {
        await openPage('settings').catch((e) => (actionError = refusal(t('editor.error.settings'), e)))
      }
      // A share already going on (or whose events came first): read it, its
      // next event may be far.
      const id = result?.share_id ?? null
      if (id !== null && share?.id !== id) {
        const found = await sharesList().then(
          (list) => list.find((s) => s.id === id) ?? null,
          () => null,
        )
        if (found) share = followShare(share, found, exportEvent ? shareOffer(exportEvent) : null)
      }
    } finally {
      sharing = false
    }
  }

  function dropShare(): void {
    share = null
    shareInfo = null
  }

  // Keyboard.

  function onKey(event: KeyboardEvent): void {
    if (event.defaultPrevented || !view || !edit || !player) return
    // The confirmation of « Tout réinitialiser » is open.
    if (document.querySelector('dialog:modal')) return
    if (draft && event.key === 'Escape') {
      event.preventDefault()
      draft = null
      return
    }
    const command = editorKey(event)
    if (!command) return
    event.preventDefault()
    if (event.repeat && !REPEATED.has(command)) return
    const at = player.position
    const { fps, duration_ms: duration } = view
    /// To see one frame, playback stops.
    const step = (count: number) => {
      player?.pause()
      player?.seek(stepFrames(at, count, fps, duration))
    }
    switch (command) {
      case 'play':
        player.toggle()
        break
      case 'start':
        moveStart(at)
        break
      case 'end':
        moveEnd(at)
        break
      case 'split':
        commit(splitAt(edit, at))
        break
      case 'toggle_piece': {
        const index = selected ?? pieceAt(edit, at)
        if (index !== null) toggle(index)
        break
      }
      case 'undo':
        undo()
        break
      case 'redo':
        redo()
        break
      case 'frame_back':
        step(-1)
        break
      case 'frame_on':
        step(1)
        break
      case 'second_back':
        player.seek(at - 1000)
        break
      case 'second_on':
        player.seek(Math.min(duration, at + 1000))
        break
      case 'go_start':
        player.seek(edit.start_ms)
        break
      case 'go_end':
        player.seek(edit.end_ms)
        break
      case 'zoom_in':
        zoomIn(ZOOM_STEP)
        break
      case 'zoom_out':
        zoomIn(1 / ZOOM_STEP)
        break
      case 'zoom_all':
        zoom = null
        break
    }
  }

  async function load(id: number): Promise<void> {
    wanted = id
    opened = openedAs(id)
    loading = true
    error = null
    // The clip shown keeps its last change: once another one is loaded,
    // its settings can no longer be saved.
    await flushSave()
    if (gone || wanted !== id) return
    try {
      const loaded = await editorLoad(id)
      if (gone || wanted !== id) return
      shot = null
      shotName = null
      player?.destroy()
      outputMissing = null
      player = new Player(
        loaded.tracks.flatMap((t) => (t.track === 'gvm' ? [] : [{ track: t.track, url: t.url }])),
      )
      player.onTime = (ms) => (position = ms)
      player.onPlaying = (p) => (playing = p)
      player.onOutputMissing = (name) => (outputMissing = name)
      view = loaded
      zoom = null
      presets = loaded.presets
      edit = loaded.state
      history.reset(loaded.state)
      syncHistory()
      lastStep = null
      plan = null
      planFor = null
      planError = null
      selectedFrom = null
      saveError = null
      actionError = null
      refused = null
      draft = null
      exportOpen = false
      liveLook = null
      overlayChosen = null
      memory = { crop: null, center: 0.5 }
      remember(loaded.state.format)
      position = loaded.state.start_ms
      if (loaded.state.start_ms > 0) player.seek(loaded.state.start_ms)
    } catch (e) {
      if (gone || wanted !== id) return
      // Another clip was asked meanwhile: its load is the one that counts.
      if (errorCode(e) === EDITOR_OVERTAKEN) return
      // A screenshot: the screenshot editor loads it.
      if (errorCode(e) === EDITOR_IMAGE) {
        player?.destroy()
        player = null
        view = null
        edit = null
        exportOpen = false
        shotName = null
        shot = id
        shotLoads++
        return
      }
      error = errorText(e)
    } finally {
      if (wanted === id) loading = false
    }
  }

  onMount(() => {
    const stops: Unlisten[] = []
    const keep = (stop: Unlisten) => {
      if (gone) stop()
      else stops.push(stop)
    }
    // « Éditer » on another clip while the page is shown.
    void onEditorLoad(({ id }) => void load(id)).then(keep)
    // The export of the app (maybe started before this page was shown).
    void onEditorExport((event) => {
      exportEvents.seen()
      // Another export: the share of the copy before is no longer shown.
      if (!exportEvent || shareOffer(event) !== shareOffer(exportEvent)) dropShare()
      exportEvent = event
      // The clip shown was replaced by its export, or was to be: its session
      // is closed, and its settings are in the file now.
      if (event.phase === 'done' && (event.replaced || event.error) && wanted === event.media_id) {
        if (event.replaced && pending) {
          clearTimeout(pending.timer)
          pending = null
        }
        void load(event.media_id)
      }
    }).then(keep)
    // The share of the copy exported, as it goes.
    void onShareChanged((item) => {
      const copy = exportEvent ? shareOffer(exportEvent) : null
      if (item.media_id === copy) shareInfo = null
      share = followShare(share, item, copy)
    }).then(keep)
    // The clip the page was shown for.
    // Asked once the leave of the page shown before is done.
    void leaving
      .settled()
      .then(() => editorPending())
      .then((id) => {
        if (id !== null && wanted === null) void load(id)
      })
      .catch((e) => (error = String(e)))
    // The window closes with steps not saved yet: sent at once.
    const leave = () => void flushSave()
    window.addEventListener('pagehide', leave)
    return () => {
      // Another page: the last change is saved, then the session closes
      // (its proxy stops, its files go; an export goes on).
      const shown = wanted
      gone = true
      window.removeEventListener('pagehide', leave)
      leaving.leave(() => flushSave().catch(() => {}).then(() => editorLeave(shown)))
      stops.forEach((stop) => stop())
      player?.destroy()
    }
  })
</script>

<svelte:window onkeydown={onKey} />

<div class="win" data-part="editor">
  <header class="tb" data-part="editor-header">
    <h1 class="display t" data-part="editor-title">{t('editor.title')}</h1>
    {#if shot !== null && shotName}<span class="sep" aria-hidden="true">—</span><span class="file" data-part="editor-file">{shotName}</span>
    {:else if view}<span class="sep" aria-hidden="true">—</span><span class="file" data-part="editor-file">{view.item.name}</span>{/if}
  </header>

  {#if shot !== null}
    {#key shotLoads}
      <ImageEditor bind:this={imageEditor} id={shot} onname={(name) => (shotName = name)} onclose={close} />
    {/key}
  {:else if view && edit && player}
    {@const shown = view}
    {@const state = edit}
    <div class="body" data-part="editor-body">
      <Toolbar
        kind={state.format.kind}
        width={shown.width}
        height={shown.height}
        cropping={draft !== null}
        {ratio}
        {movable}
        keys={frameKeys.length}
        atKey={frameKey !== null}
        onkey={toggleFrameKey}
        onhold={holdFrame}
        {canUndo}
        {canRedo}
        {exportOpen}
        onformat={chooseFormat}
        oncrop={openCrop}
        onratio={chooseRatio}
        onwhole={() => {
          ratio = null
          draft = whole()
        }}
        oncropcancel={() => (draft = null)}
        oncropapply={applyCrop}
        onundo={undo}
        onredo={redo}
        onreset={() => void resetAll()}
        onclose={close}
        onexport={toggleExport}
        {lookOpen}
        onlook={() => {
          lookOpen = !lookOpen
          if (lookOpen) {
            overlayOpen = false
            void readLooks()
          }
        }}
        {overlayOpen}
        onoverlay={() => {
          overlayOpen = !overlayOpen
          if (overlayOpen) lookOpen = false
        }}
      />

      {#if exportOpen}
        <div class="export" data-part="export-popover">
          <ExportPanel
            view={shown}
            {presets}
            edit={state}
            plan={currentPlan}
            planError={planFor === edit ? planError : null}
            {busy}
            onquality={(q) => edit && commit(setQuality(edit, q))}
            oncontainer={(c) => edit && edit.container !== c && commit({ ...edit, container: c })}
            onpreset={(name) => edit && commit(setPreset(edit, name))}
            onimport={importPreset}
            onsave={savePreset}
            ondelete={deletePreset}
            onexport={startExport}
            onclose={closeExport}
          />
        </div>
      {/if}

      {#if exportEvent}
        <div class="status">
          <ExportStatus
            event={exportEvent}
            name={exportName}
            onpause={editorPauseBuffer}
            oncancel={cancelExport}
            onshow={libraryShow}
            onreveal={libraryRevealPath}
            {share}
            {shareInfo}
            {sharing}
            onshare={shareCopy}
            onsharecancel={shareCancel}
            ondismiss={() => {
              exportEvent = null
              exportName = null
              dropShare()
            }}
          />
        </div>
      {/if}

      {#if notices.length > 0}<div class="notices" data-part="editor-notices"><Notices {notices} /></div>{/if}

      <div class="view" data-part="editor-view">
        <div class="picture" data-part="editor-picture">
          {#key view}
            <Preview view={shown} {player} format={state.format} look={lookCss}>
              {#snippet overlay({ width, height, video })}
                <FrameOverlay
                  {width}
                  {height}
                  {video}
                  format={shownFormat ?? state.format}
                  source={{ width: shown.width, height: shown.height }}
                  {draft}
                  {ratio}
                  oncenter={moveFrame}
                  onslide={slideFrame}
                  ondraft={(crop) => (draft = crop)}
                />
              {/snippet}
              {#snippet above(box)}
                {#if !draft && state.overlays.length > 0}
                  <OverlayLayer
                    frame={outputFrame(whileSliding(shownFormat ?? state.format, slidingCenter), shown.width, shown.height, box)}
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
                {/if}
              {/snippet}
            </Preview>
          {/key}
          {#if looked}<p class="approx" data-part="look-note">{t('editor.look.note')}</p>{/if}
        </div>
        {#if lookOpen}
          <LookPanel
            values={state.look}
            lookName={state.look_name}
            {looks}
            onchange={(values, name, merge) => {
              liveLook = null
              if (edit) commit(setLook(edit, values, name), merge)
            }}
            onlive={(values) => (liveLook = values)}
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

      <div class="ctrl" data-part="play-bar">
        <button
          class="play"
          data-part="play-button"
          aria-label={playing ? t('editor.pause') : t('editor.play')}
          title={t('common.with_shortcut', {
            label: playing ? t('editor.pause') : t('editor.play'),
            shortcut: t('common.key.space'),
          })}
          onclick={() => player?.toggle()}
        >
          {#key playing}<Icon name={playing ? 'pause' : 'play'} size={14} />{/key}
        </button>
        <span class="tc" data-part="timecode">
          {formatClock(outputMsIn(ranges, position, spans))} / {formatClock(total)}{#if changed}&nbsp;{t(changed === 'cuts' ? 'editor.after_cuts' : changed === 'speed' ? 'editor.after_speed' : 'editor.after_cuts_speed')}{/if}
        </span>
        <span class="grow"></span>
        {#if tracks.length === 0}
          <!-- No sound section for a clip without sound: the fades (of the
               picture too) are set here. -->
          <FadeSelect edit={state} oncommit={(next) => commit(next)} />
        {/if}
        {#if headFrom !== null}
          {@const from = headFrom}
          <span class="lbl-sm" data-part="speed-label" aria-hidden="true">{t('editor.speed.label')}</span>
          <Select
            class="sm"
            label={t('editor.speed.aria', { from: formatClock(from) })}
            value={speedOf(state, from)}
            options={speeds}
            onchange={(speed) => edit && commit(setSpeed(edit, from, speed))}
          />
        {/if}
        {#if piece && selected !== null}
          {@const index = selected}
          <button
            class="btn sm"
            data-part="piece-action"
            class:pri={!piece.removed}
            title={t('common.key.delete')}
            onclick={() => toggle(index)}
          >
            {pieceAction}
          </button>
        {/if}
        <button class="btn sm" data-part="split-here" title="S" onclick={() => edit && commit(splitAt(edit, position))}>
          <Icon name="scissors" size={14} />{t('editor.split_here')}
        </button>
        <button class="btn sm" data-part="start-here" title="I" onclick={() => moveStart(position)}>
          <Icon name="mark-in" size={14} />{t('editor.start_here')}
        </button>
        <button class="btn sm" data-part="end-here" title="O" onclick={() => moveEnd(position)}>
          {t('editor.end_here')}<Icon name="mark-out" size={14} />
        </button>
      </div>

      <div class="track-grid" data-part="timeline-row">
        <div class="zoom" data-part="timeline-zoom" role="group" aria-label={t('editor.zoom')}>
          <button
            class="btn sm"
            data-part="timeline-zoom-out"
            aria-label={t('editor.zoom.out')}
            title={t('common.with_shortcut', { label: t('editor.zoom.out'), shortcut: 'Ctrl+-' })}
            disabled={zoomed <= 1}
            onclick={() => zoomIn(1 / ZOOM_STEP)}>−</button
          >
          <button
            class="btn sm level"
            data-part="timeline-zoom-all"
            aria-label={t('editor.zoom.all')}
            title={t('common.with_shortcut', { label: t('editor.zoom.all'), shortcut: 'Ctrl+0' })}
            disabled={zoomed <= 1}
            onclick={() => (zoom = null)}>×{formatNumber(zoomed, { maximumFractionDigits: zoomed < 10 ? 1 : 0 })}</button
          >
          <button
            class="btn sm"
            data-part="timeline-zoom-in"
            aria-label={t('editor.zoom.in')}
            title={t('common.with_shortcut', { label: t('editor.zoom.in'), shortcut: 'Ctrl++' })}
            disabled={part.to - part.from <= MIN_SPAN_MS}
            onclick={() => zoomIn(ZOOM_STEP)}>+</button
          >
        </div>
        <Timeline
          duration={shown.duration_ms}
          shown={part}
          onshown={(next) => (zoom = next)}
          edit={state}
          {ranges}
          filmstrip={shown.filmstrip_url}
          {position}
          {selected}
          keys={frameKeys}
          onkeyremove={(at) => edit && commit(removeKey(edit, at))}
          onseek={(ms) => player?.seek(ms)}
          onselect={(i) => (selectedFrom = i !== null && edit ? (pieces(edit)[i]?.from ?? null) : null)}
          onstart={moveStart}
          onend={moveEnd}
        />
      </div>

      {#if tracks.length > 0}
        <Lanes {tracks} edit={state} {ranges} duration={shown.duration_ms} {part} oncommit={commit} onlive={live} />
      {/if}
    </div>
  {:else}
    <div class="empty" class:opening={loading && !error} data-part="editor-empty">
      {#if error}
        <p class="error" role="alert">{error}</p>
      {:else if loading}
        <Opening {opened} label={t('editor.loading')} />
      {:else}
        <p class="muted">{t('editor.empty')}</p>
      {/if}
    </div>
  {/if}
</div>
{#if confirming}
  {@const { name, answer } = confirming}
  <ConfirmPublic {name} onconfirm={() => answer(true)} onclose={() => answer(false)} />
{/if}

<style>
  @layer windows11 {
    .win {
      flex: 1;
      min-height: 0;
      display: flex;
      flex-direction: column;
      color: var(--tx);
      font-size: 13px;
    }

    .tb {
      height: 52px;
      flex: none;
      display: flex;
      align-items: center;
      gap: 10px;
      padding: 0 14px;
      font-size: 14px;
      user-select: none;
      min-width: 0;
    }

    .t {
      margin: 0;
      font-size: 20px;
      line-height: 28px;
    }

    .sep {
      color: var(--mut);
    }

    .file {
      font-weight: 600;
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
    }

    .body {
      flex: 1;
      min-height: 0;
      display: flex;
      flex-direction: column;
      padding: 0 14px 14px;
    }

    /* « Exporter… »: under the button, over the image. */
    .body {
      position: relative;
    }

    .export {
      position: absolute;
      top: 40px;
      right: 14px;
      z-index: 10;
    }

    .status {
      margin-bottom: 10px;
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

    .notices {
      display: flex;
      flex-direction: column;
      gap: 6px;
      margin-bottom: 10px;
    }

    /* The image, and the look panel at its side (as in Photos). */
    .view {
      flex: 1;
      min-height: 0;
      display: flex;
      gap: 10px;
    }

    .picture {
      flex: 1;
      min-width: 0;
      min-height: 0;
      display: flex;
      flex-direction: column;
    }

    .approx {
      margin: 4px 0 0;
      font-size: 12px;
      color: var(--dim);
    }

    .lbl-sm {
      font-size: 12.5px;
      color: var(--mut);
    }

    .ctrl :global(.sel.sm) {
      height: 28px;
      font-size: 12.5px;
    }

    .ctrl {
      display: flex;
      align-items: center;
      gap: 8px;
      padding: 8px 0;
      flex: none;
    }

    .play {
      width: 32px;
      height: 32px;
      border-radius: 50%;
      background: var(--tx);
      color: var(--main);
      display: grid;
      place-items: center;
      flex: none;
    }

    .play:hover,
    .play:focus-visible {
      filter: brightness(0.9);
    }

    .tc {
      margin-left: 4px;
      font-size: 12px;
      color: var(--mut);
      white-space: nowrap;
    }

    .track-grid {
      display: grid;
      grid-template-columns: 170px 1fr;
      gap: 10px;
      align-items: end;
    }

    /* Beside the filmstrip (42 px over the bar). */
    .zoom {
      display: flex;
      align-items: center;
      gap: 4px;
      height: 42px;
      margin-bottom: 13px;
    }

    .zoom .btn {
      justify-content: center;
      min-width: 28px;
      padding: 0 6px;
    }

    .zoom .level {
      min-width: 48px;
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

    .muted {
      color: var(--mut);
    }

    .error {
      color: var(--danger);
    }
  }
</style>
