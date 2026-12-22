<script lang="ts">
  import Icon from '../lib/Icon.svelte'
  import { t } from '../lib/i18n.svelte'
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
    movable,
    keys,
    atKey,
    onkey,
    onhold,
    canUndo,
    canRedo,
    exportOpen,
    lookOpen,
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
    onlook,
    overlayOpen,
    onoverlay,
  }: {
    kind: FormatKind
    /// The size of the clip (for « Original 21:9 »).
    width: number
    height: number
    cropping: boolean
    ratio: number | null
    /// The vertical frame can move; how many positions it has, whether the
    /// playhead is on one, and its two buttons.
    movable: boolean
    keys: number
    atKey: boolean
    onkey: () => void
    onhold: () => void
    canUndo: boolean
    canRedo: boolean
    exportOpen: boolean
    /// The look panel is shown.
    lookOpen: boolean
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
    onlook: () => void
    /// The overlays panel is shown.
    overlayOpen: boolean
    onoverlay: () => void
  } = $props()

  let formats = $derived<{ value: FormatKind; label: string }[]>([
    { value: 'original', label: t('editor.format.original', { aspect: aspectName(width, height) }).trim() },
    { value: 'vertical_crop', label: t('editor.format.vertical_crop') },
    { value: 'vertical_blur', label: t('editor.format.vertical_blur') },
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

<div class="tools" data-part="editor-toolbar">
  {#if cropping}
    <span class="lbl" data-part="toolbar-label" id="crop-t">{t('editor.crop.label')}</span>
    <div class="seg" data-part="crop-ratios" role="radiogroup" aria-labelledby="crop-t">
      {#each ASPECTS as option (option.ratio)}
        <label data-part="crop-ratio" class:on={ratio === option.ratio}>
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
    <button class="btn sm" onclick={onwhole}>{t('editor.crop.whole')}</button>
    <span class="hint" data-part="toolbar-hint">{t('editor.crop.hint')}</span>
    <span class="grow"></span>
    <button class="btn sm" onclick={oncropcancel}>{t('common.cancel')}</button>
    <button class="btn sm pri" onclick={oncropapply}><Icon name="check" size={14} />{t('editor.crop.apply')}</button>
  {:else}
    <span class="lbl" data-part="toolbar-label" id="format-t">{t('editor.format.label')}</span>
    <div class="seg" data-part="format-picker" role="radiogroup" aria-labelledby="format-t">
      {#each formats as option (option.value)}
        <label data-part="format-option" class:on={kind === option.value}>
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
      <button class="btn sm" onclick={oncrop}><Icon name="crop" size={14} />{t('editor.crop.open')}</button>
    {/if}
    {#if movable}
      <button class="btn sm" data-part="frame-key" title={t('editor.moves.hint')} onclick={onkey}>
        <Icon name={atKey ? 'x' : 'plus'} size={14} />{atKey ? t('editor.moves.remove') : keys ? t('editor.moves.add') : t('editor.moves.start')}
      </button>
      {#if keys > 0}
        <button class="btn sm" data-part="frame-hold" title={t('editor.moves.hold_hint')} onclick={onhold}>{t('editor.moves.hold')}</button>
      {/if}
    {/if}
    <button class="btn sm" data-part="look-toggle" class:on={lookOpen} aria-pressed={lookOpen} onclick={onlook}>
      <Icon name="palette" size={14} />{t('editor.look.open')}
    </button>
    <button class="btn sm" data-part="overlay-toggle" class:on={overlayOpen} aria-pressed={overlayOpen} onclick={onoverlay}>
      <Icon name="image" size={14} />{t('editor.overlay.open')}
    </button>
    <span class="grow"></span>
    <button class="btn sm" disabled={!canUndo} onclick={onundo}
      title={t('common.with_shortcut', { label: t('editor.undo'), shortcut: 'Ctrl+Z' })}>
      <Icon name="undo" size={14} />{t('editor.undo')}
    </button>
    <button class="btn sm" disabled={!canRedo} onclick={onredo}
      title={t('common.with_shortcut', { label: t('editor.redo'), shortcut: 'Ctrl+Y' })}>
      <Icon name="redo" size={14} />{t('editor.redo')}
    </button>
    <button class="btn sm" onclick={() => (confirming = true)}>{t('editor.reset')}</button>
    <button class="btn sm" onclick={onclose}>{t('common.close')}</button>
    <button
      class="btn sm pri"
      data-part="export-button"
      bind:this={exportButton}
      aria-expanded={exportOpen}
      aria-haspopup="dialog"
      onclick={() => exportButton && onexport(exportButton)}>{t('editor.export.open')}</button
    >
  {/if}
</div>

{#if confirming}
  <dialog
    bind:this={dialog}
    data-part="reset-dialog"
    onclose={() => (confirming = false)}
    aria-labelledby="reset-t"
    aria-describedby="reset-d"
  >
    <h2 id="reset-t" class="display" data-part="reset-dialog-title">{t('editor.reset.title')}</h2>
    <p id="reset-d" data-part="reset-dialog-text">{t('editor.reset.text')}</p>
    <div class="actions" data-part="reset-dialog-actions">
      <button
        class="btn danger"
        onclick={() => {
          onreset()
          dialog?.close()
        }}>{t('editor.reset')}</button
      >
      <button class="btn" bind:this={keep} onclick={() => dialog?.close()}>{t('editor.reset.keep')}</button>
    </div>
  </dialog>
{/if}

<style>
  @layer windows11 {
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

    .btn.sm.on {
      background: var(--acc-bg);
      border-color: transparent;
      color: var(--acc);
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
      border-radius: var(--radius-ctl);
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
      border-radius: var(--radius-card);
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
  }
</style>
