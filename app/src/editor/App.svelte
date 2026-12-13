<script lang="ts">
  import { onMount } from 'svelte'

  import { editorLoad, editorPending, editorPlan, editorSave, onEditorLoad, type Unlisten } from '../lib/api'
  import Icon from '../lib/Icon.svelte'
  import Notices, { type Notice } from '../lib/Notices.svelte'
  import type { EditorView, EditState, ExportPlan } from '../lib/types'
  import {
    History,
    effectiveGains,
    keptRanges,
    pieces,
    setEnd,
    setGain,
    setStart,
    splitAt,
    toggleRemoved,
    type GainTrack,
  } from './edit'
  import Lanes from './Lanes.svelte'
  import { Player } from './player'
  import Preview from './Preview.svelte'
  import Timeline from './Timeline.svelte'
  import { formatClock, outputMsIn, planRanges, totalMs } from './timeline'

  // The editor window (mockup B): the tools, the preview, the play bar, the
  // timeline, the tracks. The edit lives here: every change made (end of a
  // drag, a click) goes through `commit`, which keeps it for Annuler /
  // Rétablir and saves it (`editor_save`, in order).
  //
  // Task 11 puts its Toolbar (format, Rogner…, Exporter…), FrameOverlay
  // (`overlay` of the Preview), export panel and keyboard shortcuts on the
  // functions of this page: `commit`, `undo`, `redo`, `player`, `plan`.

  /// Answer of `editor_load` overtaken by another clip: not an error.
  const OVERTAKEN = 'Un autre clip a été ouvert dans l’éditeur'
  const OVERTAKEN_ASCII = "Un autre clip a été ouvert dans l'éditeur"

  let view = $state.raw<EditorView | null>(null)
  let edit = $state.raw<EditState | null>(null)
  let error = $state<string | null>(null)
  let loading = $state(false)
  /// The last clip asked: an older load that ends later is ignored.
  let wanted: number | null = null

  const history = new History<EditState | null>(null)
  let canUndo = $state(false)
  let canRedo = $state(false)

  let player = $state.raw<Player | null>(null)
  let position = $state(0)
  let playing = $state(false)
  /// The piece selected on the timeline, by its start (an index would move
  /// with a new cut before it).
  let selectedFrom = $state<number | null>(null)
  /// The plan of the core for the edit as it is (fast mode: the cuts moved
  /// to keyframes).
  let plan = $state.raw<ExportPlan | null>(null)
  let saveError = $state<string | null>(null)
  let refused = $state<string | null>(null)
  let saving: Promise<void> = Promise.resolve()

  /// The tracks the player plays (never « Jeu + Voix + Micro »).
  let tracks = $derived(view?.tracks.filter((t) => t.track !== 'gvm') ?? [])
  let present = $derived(tracks.map((t) => t.track))
  /// Fast mode shows what the core will write.
  let fastPlan = $derived(edit?.quality === 'fast' && plan?.quality === 'fast' ? plan : null)
  let ranges = $derived(fastPlan ? planRanges(fastPlan.segments_us) : edit ? keptRanges(edit) : [])
  let total = $derived(totalMs(ranges))
  let cut = $derived(!!view && total !== view.duration_ms)
  let selected = $derived.by(() => {
    const i = edit && selectedFrom !== null ? pieces(edit).findIndex((p) => p.from === selectedFrom) : -1
    return i >= 0 ? i : null
  })
  let piece = $derived(edit && selected !== null ? pieces(edit)[selected] : null)
  let notices = $derived.by(() => {
    const list: Notice[] = []
    if (view?.warning) list.push({ key: 'warning', tone: 'info', text: view.warning })
    if (saveError) {
      list.push({
        key: 'save',
        tone: 'danger',
        title: 'Les réglages n’ont pas été enregistrés.',
        detail: saveError,
        dismiss: () => (saveError = null),
      })
    }
    if (refused) list.push({ key: 'refused', tone: 'info', text: refused, dismiss: () => (refused = null) })
    return list
  })

  $effect(() => {
    player?.setRanges(ranges)
  })

  $effect(() => {
    if (player && edit) player.setGains(effectiveGains(edit.audio, present))
  })

  // The plan follows the edit (a little after the last change).
  $effect(() => {
    const id = view?.item.id
    const state = edit
    if (id === undefined || !state || !view) return
    const preset = state.preset ?? view.presets.find((p) => p.format === state.format.kind)?.name ?? 'Original'
    const timer = setTimeout(() => {
      editorPlan(id, state, preset)
        .then((p) => {
          if (edit === state) plan = p
        })
        .catch(() => {
          if (edit === state) plan = null
        })
    }, 150)
    return () => clearTimeout(timer)
  })

  function syncHistory(): void {
    canUndo = history.canUndo
    canRedo = history.canRedo
  }

  function save(state: EditState): void {
    const id = view?.item.id
    if (id === undefined) return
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

  /// A change made: kept for Annuler / Rétablir, saved. `next === edit`
  /// (a change the model refused) does nothing.
  export function commit(next: EditState): void {
    if (!edit || next === edit) return
    history.push(next)
    edit = next
    refused = null
    syncHistory()
    save(next)
  }

  export function undo(): void {
    if (!history.canUndo) return
    edit = history.undo()
    syncHistory()
    if (edit) save(edit)
  }

  export function redo(): void {
    if (!history.canRedo) return
    edit = history.redo()
    syncHistory()
    if (edit) save(edit)
  }

  const TOO_SHORT = 'Il faut garder au moins 100 ms du clip.'

  /// A change of the cuts: made, or said refused when the model kept the
  /// state although something was asked (less than 100 ms would stay).
  function cutChange(next: EditState, asked: boolean): void {
    if (next !== edit) commit(next)
    else if (asked) refused = TOO_SHORT
  }

  function moveStart(ms: number): void {
    if (edit) cutChange(setStart(edit, ms), Math.round(ms) !== edit.start_ms)
  }

  function moveEnd(ms: number): void {
    if (edit) cutChange(setEnd(edit, ms), Math.round(ms) !== edit.end_ms)
  }

  function toggle(piece: number): void {
    if (edit) cutChange(toggleRemoved(edit, piece), true)
  }

  function live(track: GainTrack, gain: number): void {
    if (player && edit) player.setGains(effectiveGains(setGain(edit, track, gain).audio, present))
  }

  async function load(id: number): Promise<void> {
    wanted = id
    loading = true
    error = null
    try {
      const loaded = await editorLoad(id)
      if (wanted !== id) return
      player?.destroy()
      player = new Player(
        loaded.tracks.flatMap((t) => (t.track === 'gvm' ? [] : [{ track: t.track, url: t.url }])),
      )
      player.onTime = (ms) => (position = ms)
      player.onPlaying = (p) => (playing = p)
      view = loaded
      edit = loaded.state
      history.reset(loaded.state)
      syncHistory()
      plan = null
      selectedFrom = null
      saveError = null
      refused = null
      position = loaded.state.start_ms
      if (loaded.state.start_ms > 0) player.seek(loaded.state.start_ms)
    } catch (e) {
      if (wanted !== id) return
      const message = String(e)
      // Another clip was asked meanwhile: its load is the one that counts.
      if (message.includes(OVERTAKEN) || message.includes(OVERTAKEN_ASCII)) return
      error = message
    } finally {
      if (wanted === id) loading = false
    }
  }

  onMount(() => {
    let unlisten: Unlisten | undefined
    let gone = false
    // « Éditer » on another clip while the window is open.
    void onEditorLoad(({ id }) => void load(id)).then((stop) => {
      if (gone) stop()
      else unlisten = stop
    })
    // The clip the window was opened for.
    void editorPending()
      .then((id) => {
        if (id !== null && wanted === null) void load(id)
      })
      .catch((e) => (error = String(e)))
    return () => {
      gone = true
      unlisten?.()
      player?.destroy()
    }
  })
</script>

<div class="win">
  <header class="tb">
    <svg class="logo" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="square" aria-hidden="true"
      ><path d="M1.5 5V1.5H5M11 1.5h3.5V5M14.5 11v3.5H11M5 14.5H1.5V11" /><circle cx="8" cy="8" r="2.3" fill="currentColor" stroke="none" /></svg
    >
    <span class="t">Éditeur —</span>
    <span class="file">{view?.item.name ?? ''}</span>
  </header>

  {#if view && edit && player}
    <div class="body">
      <!-- Task 11: the Toolbar (format, Rogner…, Fermer, Exporter…) comes here. -->
      <div class="tools">
        <span class="grow"></span>
        <button class="btn sm" disabled={!canUndo} onclick={undo}><Icon name="undo" size={14} />Annuler</button>
        <button class="btn sm" disabled={!canRedo} onclick={redo}><Icon name="redo" size={14} />Rétablir</button>
      </div>

      {#if notices.length > 0}<div class="notices"><Notices {notices} /></div>{/if}

      {#key view}
        <Preview {view} {player} format={edit.format} />
      {/key}

      <div class="ctrl">
        <button
          class="play"
          aria-label={playing ? 'Pause' : 'Lecture'}
          title={playing ? 'Pause' : 'Lecture'}
          onclick={() => player?.toggle()}
        >
          <Icon name={playing ? 'pause' : 'play'} size={14} />
        </button>
        <span class="tc">
          {formatClock(outputMsIn(ranges, position))} / {formatClock(total)}{#if cut}&nbsp;(après coupes){/if}
        </span>
        <span class="grow"></span>
        {#if piece && selected !== null}
          {@const index = selected}
          <button
            class="btn sm"
            class:pri={!piece.removed}
            onclick={() => toggle(index)}
          >
            {piece.removed ? 'Rétablir ce passage' : 'Retirer ce passage'}
          </button>
        {/if}
        <button class="btn sm" onclick={() => edit && commit(splitAt(edit, position))}>
          <Icon name="scissors" size={14} />Couper ici
        </button>
        <button class="btn sm" onclick={() => moveStart(position)}>
          <Icon name="mark-in" size={14} />Début ici
        </button>
        <button class="btn sm" onclick={() => moveEnd(position)}>
          Fin ici<Icon name="mark-out" size={14} />
        </button>
      </div>

      <div class="track-grid">
        <span></span>
        <Timeline
          duration={view.duration_ms}
          {edit}
          {ranges}
          filmstrip={view.filmstrip_url}
          {position}
          {selected}
          onseek={(ms) => player?.seek(ms)}
          onselect={(i) => (selectedFrom = i !== null && edit ? (pieces(edit)[i]?.from ?? null) : null)}
          onstart={moveStart}
          onend={moveEnd}
        />
      </div>

      {#if tracks.length > 0}
        <Lanes {tracks} {edit} {ranges} duration={view.duration_ms} oncommit={commit} onlive={live} />
      {/if}
    </div>
  {:else}
    <main class="empty">
      {#if error}
        <p class="error" role="alert">{error}</p>
      {:else if loading}
        <p class="muted">Ouverture du clip…</p>
      {:else}
        <p class="muted">Aucun clip ouvert.</p>
      {/if}
    </main>
  {/if}
</div>

<style>
  .win {
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--mica);
    color: var(--tx);
    font-size: 13px;
  }

  .tb {
    height: 44px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 14px;
    font-size: 12px;
    user-select: none;
    min-width: 0;
  }

  .logo {
    width: 16px;
    height: 16px;
    margin-right: 2px;
    color: var(--acc);
    flex: none;
  }

  .t {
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

  .tools {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 2px 0 10px;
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

  .empty {
    flex: 1;
    padding: 24px 28px;
    background: var(--main);
  }

  .muted {
    color: var(--mut);
  }

  .error {
    color: var(--danger);
  }
</style>
