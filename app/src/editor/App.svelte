<script lang="ts">
  import { onMount } from 'svelte'

  import { editorLoad, editorPending, onEditorLoad, type Unlisten } from '../lib/api'
  import type { EditorView } from '../lib/types'

  // The first page of the editor: it loads the clip it is asked to show and
  // names it. The player, the timeline and the panels come with the
  // editor's own components.

  let view = $state.raw<EditorView | null>(null)
  let error = $state<string | null>(null)
  let loading = $state(false)
  /// The last clip asked: an older load that ends later is ignored.
  let wanted: number | null = null

  async function load(id: number): Promise<void> {
    wanted = id
    loading = true
    error = null
    try {
      const loaded = await editorLoad(id)
      if (wanted !== id) return
      view = loaded
    } catch (e) {
      if (wanted !== id) return
      view = null
      error = String(e)
    }
    loading = false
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
    }
  })
</script>

<main>
  <h1>Éditeur</h1>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {:else if view}
    <p class="name">{view.item.name}</p>
    {#if view.warning}<p class="warning">{view.warning}</p>{/if}
  {:else if loading}
    <p class="muted">Ouverture du clip…</p>
  {:else}
    <p class="muted">Aucun clip ouvert.</p>
  {/if}
</main>

<style>
  main {
    height: 100%;
    padding: 24px 28px;
    background: var(--main);
    color: var(--tx);
  }

  h1 {
    margin: 0 0 12px;
    font-size: 20px;
    font-weight: 600;
  }

  p {
    margin: 0 0 8px;
  }

  .muted,
  .warning {
    color: var(--mut);
  }

  .error {
    color: var(--danger);
  }
</style>
