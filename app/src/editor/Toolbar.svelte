<script lang="ts">
  import Icon from '../lib/Icon.svelte'
  import type { FormatKind } from '../lib/types'
  import { aspectName } from './edit'
  import { ASPECTS } from './frame'

  // The bar above the image (mockup B): « FORMAT » Original | Vertical ·
  // rognage | Vertical · fond flou, « Rogner… » (Original only), Annuler,
  // Rétablir, « Tout réinitialiser » (asked first), Fermer, « Exporter… ».
  // While « Rogner… » is open it gives its own tools instead: the
  // proportions, « Image entière », Annuler and Valider.
  let {
    kind,
    width,
    height,
    cropping,
    ratio,
    canUndo,
    canRedo,
    exportOpen,
    onformat,
    oncrop,
    onratio,
    onwhole,
    oncropcancel,
    oncropapply,
    onundo,
    onredo,
    onreset,
    onclose,
    onexport,
  }: {
    kind: FormatKind
    /// The size of the clip (for « Original 21:9 »).
    width: number
    height: number
    cropping: boolean
    ratio: number | null
    canUndo: boolean
    canRedo: boolean
    exportOpen: boolean
    onformat: (kind: FormatKind) => void
    oncrop: () => void
    onratio: (ratio: number | null) => void
    onwhole: () => void
    oncropcancel: () => void
    oncropapply: () => void
    onundo: () => void
    onredo: () => void
    onreset: () => void
    onclose: () => void
    onexport: (button: HTMLButtonElement) => void
  } = $props()

  let formats = $derived<{ value: FormatKind; label: string }[]>([
    { value: 'original', label: `Original ${aspectName(width, height)}`.trim() },
    { value: 'vertical_crop', label: 'Vertical · rognage' },
    { value: 'vertical_blur', label: 'Vertical · fond flou' },
  ])

  let confirming = $state(false)
  let dialog = $state<HTMLDialogElement>()
  let keep = $state<HTMLButtonElement>()
  let exportButton = $state<HTMLButtonElement>()

  $effect(() => {
    if (confirming && dialog && !dialog.open) {
      dialog.showModal()
      // Enter must not reset by mistake.
      keep?.focus()
    }
  })
</script>

<div class="tools">
  {#if cropping}
    <span class="lbl" id="crop-t">ROGNAGE</span>
    <div class="seg" role="radiogroup" aria-labelledby="crop-t">
      {#each ASPECTS as option (option.label)}
        <label class:on={ratio === option.ratio}>
          <input
            class="visually-hidden"
            type="radio"
            name="crop-ratio"
            checked={ratio === option.ratio}
            onchange={() => onratio(option.ratio)}
          />{option.label}
        </label>
      {/each}
    </div>
    <button class="btn sm" onclick={onwhole}>Image entière</button>
    <span class="hint">Glissez le cadre ou ses poignées sur l’image.</span>
    <span class="grow"></span>
    <button class="btn sm" onclick={oncropcancel}>Annuler</button>
    <button class="btn sm pri" onclick={oncropapply}><Icon name="check" size={14} />Valider</button>
  {:else}
    <span class="lbl" id="format-t">FORMAT</span>
    <div class="seg" role="radiogroup" aria-labelledby="format-t">
      {#each formats as option (option.value)}
        <label class:on={kind === option.value}>
          <input
            class="visually-hidden"
            type="radio"
            name="format"
            value={option.value}
            checked={kind === option.value}
            onchange={() => onformat(option.value)}
          />{option.label}
        </label>
      {/each}
    </div>
    {#if kind === 'original'}
      <button class="btn sm" onclick={oncrop}><Icon name="crop" size={14} />Rogner…</button>
    {/if}
    <span class="grow"></span>
    <button class="btn sm" disabled={!canUndo} onclick={onundo} title="Annuler (Ctrl+Z)">
      <Icon name="undo" size={14} />Annuler
    </button>
    <button class="btn sm" disabled={!canRedo} onclick={onredo} title="Rétablir (Ctrl+Y)">
      <Icon name="redo" size={14} />Rétablir
    </button>
    <button class="btn sm" onclick={() => (confirming = true)}>Tout réinitialiser</button>
    <button class="btn sm" onclick={onclose}>Fermer</button>
    <button
      class="btn sm pri"
      bind:this={exportButton}
      aria-expanded={exportOpen}
      aria-haspopup="dialog"
      onclick={() => exportButton && onexport(exportButton)}>Exporter…</button
    >
  {/if}
</div>

{#if confirming}
  <dialog
    bind:this={dialog}
    onclose={() => (confirming = false)}
    aria-labelledby="reset-t"
    aria-describedby="reset-d"
  >
    <h2 id="reset-t" class="display">Tout réinitialiser ?</h2>
    <p id="reset-d">
      Les coupes, le format, le rognage et les réglages du son de ce clip sont effacés : il revient tel qu’il a été
      enregistré. Le fichier lui-même n’est pas touché. « Annuler » pourra encore revenir en arrière.
    </p>
    <div class="actions">
      <button
        class="btn danger"
        onclick={() => {
          onreset()
          dialog?.close()
        }}>Tout réinitialiser</button
      >
      <button class="btn" bind:this={keep} onclick={() => dialog?.close()}>Garder mes réglages</button>
    </div>
  </dialog>
{/if}

<style>
  .tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 2px 0 10px;
    min-width: 0;
  }

  .lbl {
    font-size: 11.5px;
    font-weight: 600;
    letter-spacing: 0.01em;
    color: var(--dim);
    margin-right: 2px;
  }

  .grow {
    flex: 1;
  }

  .hint {
    font-size: 12px;
    color: var(--dim);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  .btn.sm {
    height: 28px;
    padding: 0 10px;
    gap: 6px;
    font-size: 12.5px;
  }

  .seg {
    display: inline-flex;
    background: var(--sub);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 2px;
    flex: none;
  }

  .seg label {
    padding: 3px 10px;
    border-radius: 4px;
    font-size: 12px;
    color: var(--mut);
    cursor: pointer;
    white-space: nowrap;
  }

  .seg label:hover,
  .seg label:has(input:focus-visible) {
    color: var(--tx);
  }

  .seg label.on {
    background: var(--card);
    color: var(--tx);
    box-shadow: var(--shadow);
    font-weight: 600;
  }

  .seg label:has(input:focus-visible) {
    outline: 2px solid var(--acc);
    outline-offset: 1px;
  }

  dialog {
    width: 460px;
    padding: 22px 24px 20px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--dialog);
    color: var(--tx);
    box-shadow: var(--shadow-menu);
  }

  dialog::backdrop {
    background: var(--backdrop);
  }

  h2 {
    margin: 0 0 8px;
    font-size: 20px;
    line-height: 28px;
  }

  p {
    margin: 0;
    color: var(--mut);
    font-size: 13.5px;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 20px;
  }
</style>
