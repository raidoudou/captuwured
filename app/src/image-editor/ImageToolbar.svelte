<script lang="ts">
  import { ASPECTS } from '../editor/frame'
  import Icon from '../lib/Icon.svelte'
  import { t } from '../lib/i18n.svelte'

  // The bar above the screenshot, as the clip editor's: « Crop… », « Blur a
  // zone », « Look », « Overlays », Undo, Redo, « Reset all » (asked first),
  // Close. While « Crop… » is open it gives its own tools instead: the
  // proportions, « Whole image », Cancel and Apply; while « Blur a zone » is
  // open, its hint and « Done ».
  let {
    cropping,
    blurring,
    ratio,
    canUndo,
    canRedo,
    lookOpen,
    overlayOpen,
    oncrop,
    onratio,
    onwhole,
    oncropcancel,
    oncropapply,
    onblur,
    onundo,
    onredo,
    onreset,
    onclose,
    onlook,
    onoverlay,
  }: {
    cropping: boolean
    blurring: boolean
    ratio: number | null
    canUndo: boolean
    canRedo: boolean
    lookOpen: boolean
    overlayOpen: boolean
    oncrop: () => void
    onratio: (ratio: number | null) => void
    onwhole: () => void
    oncropcancel: () => void
    oncropapply: () => void
    /// « Blur a zone » opened or closed (« Done »).
    onblur: () => void
    onundo: () => void
    onredo: () => void
    onreset: () => void
    onclose: () => void
    onlook: () => void
    onoverlay: () => void
  } = $props()

  let confirming = $state(false)
  let dialog = $state<HTMLDialogElement>()
  let keep = $state<HTMLButtonElement>()

  $effect(() => {
    if (confirming && dialog && !dialog.open) {
      dialog.showModal()
      // Enter must not reset by mistake.
      keep?.focus()
    }
  })
</script>

<div class="tools" data-part="image-toolbar">
  {#if cropping}
    <span class="lbl" data-part="toolbar-label" id="image-crop-t">{t('editor.crop.label')}</span>
    <div class="seg" data-part="crop-ratios" role="radiogroup" aria-labelledby="image-crop-t">
      {#each ASPECTS as option (option.ratio)}
        <label data-part="crop-ratio" class:on={ratio === option.ratio}>
          <input
            class="visually-hidden"
            type="radio"
            name="image-crop-ratio"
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
  {:else if blurring}
    <span class="hint" data-part="toolbar-hint">{t('image_editor.blur.hint')}</span>
    <span class="grow"></span>
    <button class="btn sm" disabled={!canUndo} onclick={onundo}
      title={t('common.with_shortcut', { label: t('editor.undo'), shortcut: 'Ctrl+Z' })}>
      <Icon name="undo" size={14} />{t('editor.undo')}
    </button>
    <button class="btn sm" disabled={!canRedo} onclick={onredo}
      title={t('common.with_shortcut', { label: t('editor.redo'), shortcut: 'Ctrl+Y' })}>
      <Icon name="redo" size={14} />{t('editor.redo')}
    </button>
    <button class="btn sm pri" onclick={onblur}><Icon name="check" size={14} />{t('image_editor.blur.done')}</button>
  {:else}
    <button class="btn sm" onclick={oncrop}><Icon name="crop" size={14} />{t('editor.crop.open')}</button>
    <button class="btn sm" data-part="blur-toggle" onclick={onblur}><Icon name="eye" size={14} />{t('image_editor.blur')}</button>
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
  {/if}
</div>

{#if confirming}
  <dialog
    bind:this={dialog}
    data-part="reset-dialog"
    onclose={() => (confirming = false)}
    aria-labelledby="image-reset-t"
    aria-describedby="image-reset-d"
  >
    <h2 id="image-reset-t" class="display" data-part="reset-dialog-title">{t('editor.reset.title')}</h2>
    <p id="image-reset-d" data-part="reset-dialog-text">{t('image_editor.reset.text')}</p>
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
