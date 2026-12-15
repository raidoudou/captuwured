<script lang="ts">
  import { tick } from 'svelte'

  import Icon from '../lib/Icon.svelte'

  // Détection: executables never taken for a game (on top of the built-in
  // list of the engine).
  let { exclude = $bindable() }: { exclude: string[] } = $props()

  let typed = $state('')
  let error = $state<string | null>(null)
  let input = $state<HTMLInputElement>()

  function add(e: SubmitEvent) {
    e.preventDefault()
    const exe = typed.trim().split(/[\\/]/).pop()!.trim()
    if (!exe) return
    if (exclude.some((x) => x.toLowerCase() === exe.toLowerCase())) {
      error = `${exe} est déjà dans la liste.`
      return
    }
    exclude = [...exclude, exe]
    typed = ''
    error = null
  }

  async function remove(i: number) {
    exclude = exclude.filter((_, j) => j !== i)
    await tick()
    // The focus goes to the next « Retirer », else to the field.
    const buttons = document.querySelectorAll<HTMLButtonElement>('.excluded button')
    ;(buttons[Math.min(i, buttons.length - 1)] ?? input)?.focus()
  }
</script>

<div class="card">
  <div class="head">
    <span class="title" id="exclude-t">Exécutables exclus</span>
    <span class="desc" id="exclude-d">Jamais pris pour un jeu (lanceurs, outils d'enregistrement…), en plus de la liste intégrée.</span>
  </div>
  {#if exclude.length}
    <ul class="excluded" aria-labelledby="exclude-t">
      {#each exclude as exe, i (i)}
        <li>
          <span class="exe">{exe}</span>
          <!-- An edit of the form, undone until « Enregistrer »: no confirmation. ui-craft-detect-ignore-next-line -->
          <button class="btn ghost" aria-label="Retirer {exe}" onclick={() => remove(i)}><Icon name="x" size={14} />Retirer</button>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="empty">Aucun exécutable exclu.</p>
  {/if}
  <form class="add" onsubmit={add}>
    <input
      bind:this={input}
      class="fld"
      placeholder="exemple.exe"
      aria-label="Exécutable à exclure"
      aria-describedby="exclude-d exclude-e"
      aria-invalid={!!error}
      bind:value={typed}
      oninput={() => (error = null)}
    />
    <button class="btn" type="submit" disabled={!typed.trim()}><Icon name="plus" size={14} />Ajouter</button>
    <span class="err" id="exclude-e" aria-live="polite">{error ?? ''}</span>
  </form>
</div>

<style>
  .card {
    padding: 12px 18px 14px;
    background: var(--card);
    border: 1px solid var(--card-line);
    border-radius: 6px;
  }

  .head {
    display: flex;
    flex-direction: column;
    margin-bottom: 8px;
  }

  .title {
    font-size: 14px;
  }

  .desc,
  .empty {
    color: var(--mut);
    font-size: 12px;
  }

  ul {
    list-style: none;
    margin: 0 0 10px;
    padding: 0;
  }

  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 40px;
    border-top: 1px solid var(--line);
  }

  .exe {
    font-size: 13.5px;
  }

  .empty {
    margin: 0 0 10px;
  }

  .add {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .add .fld {
    width: 240px;
  }

  .err {
    color: var(--danger);
    font-size: 12.5px;
  }
</style>
