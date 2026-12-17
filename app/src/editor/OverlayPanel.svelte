<script lang="ts" generics="S extends Overlaid">
  import { onMount } from 'svelte'

  import { errorText } from '../lib/api'
  import Icon from '../lib/Icon.svelte'
  import { formatNumber, t } from '../lib/i18n.svelte'
  import Select from '../lib/Select.svelte'
  import type { Overlay, OverlayContent } from '../lib/types'
  import {
    addOverlay,
    cssHex,
    FONTS,
    MAX_OVERLAYS,
    MAX_TEXT,
    newGameDate,
    newText,
    type Overlaid,
    overlayText,
    removeOverlay,
    swatches,
    updateOverlay,
  } from './overlays'

  // « Overlays », on the side of the image as the look panel: add a text,
  // a logo (a PNG copied among the overlay images) or the game and date,
  // at most eight; the list of them, the one chosen (also by a click on the
  // preview) with its settings: its text, font, bold, colour (eight
  // swatches, the accent of the theme kept as its hex), shadow, opacity,
  // and « Delete ». They are placed on the preview.
  let {
    edit,
    selected,
    onselect,
    oncommit,
    onaddlogo,
  }: {
    edit: S
    selected: number | null
    onselect: (index: number | null) => void
    oncommit: (next: S, merge?: string) => void
    /// « Logo… »: the picker of the app; rejects with the reason.
    onaddlogo: () => Promise<void>
  } = $props()

  const uid = $props.id()
  /// The accent of the theme as `#RRGGBB` (the swatch stores that).
  let accent = $state('#0067C0')
  let busy = $state(false)
  let error = $state<string | null>(null)

  let full = $derived(edit.overlays.length >= MAX_OVERLAYS)
  let chosen = $derived(selected !== null ? (edit.overlays[selected] ?? null) : null)
  let colours = $derived(swatches(accent))
  let fonts = $derived(FONTS.map((f) => ({ value: f as string, label: f })))

  onMount(() => {
    // The accent as the theme resolves it, whatever form it is written in.
    const probe = document.createElement('span')
    probe.style.color = 'var(--acc)'
    probe.style.display = 'none'
    document.body.append(probe)
    accent = cssHex(getComputedStyle(probe).color) ?? accent
    probe.remove()
  })

  const nameOf = (o: Overlay) =>
    o.content.kind === 'text'
      ? t('editor.overlay.kind.text', { text: o.content.text })
      : o.content.kind === 'image'
        ? t('editor.overlay.kind.image', { file: o.content.file })
        : t('editor.overlay.kind.game_date')

  function add(overlay: Overlay): void {
    const next = addOverlay(edit, overlay)
    if (next === edit) return
    oncommit(next)
    onselect(next.overlays.length - 1)
  }

  async function addLogo(): Promise<void> {
    busy = true
    error = null
    try {
      await onaddlogo()
    } catch (e) {
      error = t('editor.overlay.error.image') + ` (${errorText(e)})`
    } finally {
      busy = false
    }
  }

  function change(index: number, overlay: Partial<Overlay>, merge?: string): void {
    oncommit(updateOverlay(edit, index, overlay), merge)
  }

  function text(index: number, content: OverlayContent, patch: Partial<Extract<OverlayContent, { kind: 'text' }>>, merge?: string): void {
    if (content.kind !== 'text') return
    change(index, { content: { ...content, ...patch } }, merge)
  }

  function remove(index: number): void {
    oncommit(removeOverlay(edit, index))
    onselect(null)
  }
</script>

<aside class="panel" data-part="overlay-panel" aria-labelledby="{uid}-t">
  <h2 id="{uid}-t" class="lbl" data-part="overlay-panel-title">{t('editor.overlay.title')}</h2>

  <div class="row" data-part="overlay-adds" role="group" aria-label={t('editor.overlay.adds')}>
    <button class="btn sm" disabled={full} onclick={() => add(newText())}>
      <Icon name="plus" size={14} />{t('editor.overlay.add_text')}
    </button>
    <button class="btn sm" disabled={full || busy} onclick={() => void addLogo()}>
      <Icon name="image" size={14} />{t('editor.overlay.add_logo')}
    </button>
    <button class="btn sm" disabled={full} onclick={() => add(newGameDate())}>
      <Icon name="game" size={14} />{t('editor.overlay.add_game_date')}
    </button>
  </div>
  {#if full}<p class="hint">{t('editor.overlay.full', { count: MAX_OVERLAYS })}</p>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}

  {#if edit.overlays.length === 0}
    <p class="hint">{t('editor.overlay.empty')}</p>
  {:else}
    <div class="list" data-part="overlay-list" role="group" aria-label={t('editor.overlay.list')}>
      {#each edit.overlays as overlay, i (i)}
        <button class="item" data-part="overlay-item" class:on={selected === i} aria-pressed={selected === i} onclick={() => onselect(selected === i ? null : i)}>
          <Icon name={overlay.content.kind === 'image' ? 'image' : overlay.content.kind === 'game_date' ? 'game' : 'rename'} size={14} />
          <span class="name">{nameOf(overlay)}</span>
        </button>
      {/each}
    </div>
  {/if}

  {#if chosen && selected !== null}
    {@const index = selected}
    {@const content = chosen.content}
    <div class="settings" data-part="overlay-settings">
      {#if content.kind === 'text'}
        <label class="name" for="{uid}-text">{t('editor.overlay.text')}</label>
        <input
          id="{uid}-text"
          class="fld"
          value={content.text}
          maxlength={MAX_TEXT}
          autocomplete="off"
          spellcheck="false"
          oninput={(e) => {
            // An emptied field changes nothing (the core refuses an empty
            // text); left empty, it shows the text kept again.
            const typed = overlayText(e.currentTarget.value)
            if (typed !== null) text(index, content, { text: typed }, `overlay-text-${index}`)
          }}
          onchange={(e) => {
            if (overlayText(e.currentTarget.value) !== e.currentTarget.value) e.currentTarget.value = content.text
          }}
        />
        <span class="name" id="{uid}-font">{t('editor.overlay.font')}</span>
        <Select
          class="sm"
          labelledby="{uid}-font"
          value={content.font}
          options={fonts}
          onchange={(font) => text(index, content, { font })}
        />
        <div class="row">
          <button class="btn sm" class:on={content.bold} aria-pressed={content.bold} onclick={() => text(index, content, { bold: !content.bold })}>
            {t('editor.overlay.bold')}
          </button>
          <button
            class="btn sm"
            class:on={content.shadow}
            aria-pressed={content.shadow}
            onclick={() => text(index, content, { shadow: !content.shadow })}
          >
            {t('editor.overlay.shadow')}
          </button>
        </div>
        <span class="name" id="{uid}-color">{t('editor.overlay.color')}</span>
        <div class="swatches" data-part="overlay-swatches" role="radiogroup" aria-labelledby="{uid}-color">
          {#each colours as swatch (swatch.key)}
            {@const on = content.color.toUpperCase() === swatch.color.toUpperCase()}
            <button
              class="swatch"
              data-part="overlay-swatch"
              class:on
              role="radio"
              aria-checked={on}
              aria-label={t(`editor.overlay.color.${swatch.key}`)}
              title={t(`editor.overlay.color.${swatch.key}`)}
              style:--swatch={swatch.color}
              onclick={() => text(index, content, { color: swatch.color })}
            ></button>
          {/each}
        </div>
      {/if}
      <div class="slider" data-part="overlay-opacity">
        <label class="name" for="{uid}-opacity">{t('editor.overlay.opacity')}</label>
        <span class="val">{formatNumber(chosen.opacity, { style: 'percent' })}</span>
        <input
          id="{uid}-opacity"
          class="range"
          type="range"
          min="0"
          max="1"
          step="0.05"
          value={chosen.opacity}
          style:--b="{chosen.opacity * 100}%"
          aria-valuetext={formatNumber(chosen.opacity, { style: 'percent' })}
          oninput={(e) => change(index, { opacity: Number(e.currentTarget.value) }, `overlay-opacity-${index}`)}
        />
      </div>
      <!-- Undone by « Undo », as every change of the edit: no confirmation. -->
      <!-- ui-craft-detect-ignore-next-line -->
      <button class="btn sm del" data-part="overlay-delete" onclick={() => remove(index)}>
        <Icon name="trash" size={14} />{t('editor.overlay.delete')}
      </button>
    </div>
  {/if}
</aside>

<style>
  /* The panel scrolls when taller than the image. */
  @layer base {
    .panel {
      overflow-y: auto !important;
    }
  }

  @layer windows11 {
    .panel {
      width: 280px;
      flex: none;
      display: flex;
      flex-direction: column;
      gap: 10px;
      padding: 12px 14px;
      border-radius: 7px;
      background: var(--card);
      border: 1px solid var(--card-line);
      min-height: 0;
    }

    .lbl {
      margin: 0;
      font-size: 11.5px;
      font-weight: 600;
      letter-spacing: 0.01em;
      color: var(--dim);
      text-transform: uppercase;
    }

    .row {
      display: flex;
      flex-wrap: wrap;
      gap: 6px;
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

    .hint {
      margin: 0;
      font-size: 12px;
      color: var(--dim);
    }

    .error {
      margin: 0;
      font-size: 12px;
      color: var(--danger);
    }

    .list {
      display: flex;
      flex-direction: column;
      gap: 2px;
    }

    .item {
      display: flex;
      align-items: center;
      gap: 8px;
      height: 32px;
      padding: 0 8px;
      border-radius: var(--radius-ctl);
      font-size: 12.5px;
      text-align: left;
      color: var(--tx);
      min-width: 0;
      position: relative;
    }

    .item:hover {
      background: var(--hover);
    }

    .item.on {
      background: var(--sub);
      font-weight: 600;
    }

    /* The accent pill of a chosen entry, as in Windows 11. */
    .item.on::before {
      content: '';
      position: absolute;
      left: 0;
      top: 8px;
      bottom: 8px;
      width: 3px;
      border-radius: 2px;
      background: var(--acc);
    }

    .item .name {
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
    }

    .settings {
      display: flex;
      flex-direction: column;
      gap: 6px;
      padding-top: 8px;
      border-top: 1px solid var(--line);
    }

    .name {
      font-size: 12.5px;
    }

    .fld {
      height: 30px;
      font-size: 13px;
    }

    .settings :global(.sel.sm) {
      height: 30px;
      font-size: 12.5px;
    }

    .swatches {
      display: flex;
      flex-wrap: wrap;
      gap: 6px;
    }

    /* A colour of the overlay (data drawn on the picture), ringed by the
       line of the theme so white and black show on any background. */
    .swatch {
      width: 24px;
      height: 24px;
      border-radius: 50%;
      background: var(--swatch);
      box-shadow: inset 0 0 0 1px var(--line-strong);
    }

    .swatch.on {
      box-shadow:
        0 0 0 2px var(--card),
        0 0 0 4px var(--acc);
    }

    .swatch:focus-visible {
      outline: 2px solid var(--acc);
      outline-offset: 3px;
    }

    .slider {
      display: grid;
      grid-template-columns: 1fr auto;
      align-items: center;
      gap: 0 6px;
      padding-top: 4px;
    }

    .val {
      font-size: 11.5px;
      color: var(--mut);
      white-space: nowrap;
    }

    .range {
      grid-column: 1 / -1;
      appearance: none;
      width: 100%;
      height: 16px;
      margin: 0;
      background: transparent;
      cursor: pointer;
    }

    .range::-webkit-slider-runnable-track {
      height: 4px;
      border-radius: 2px;
      background: linear-gradient(to right, var(--acc) var(--b), var(--line-strong) var(--b));
    }

    .range::-webkit-slider-thumb {
      appearance: none;
      width: 16px;
      height: 16px;
      margin-top: -6px;
      border-radius: 50%;
      background: var(--acc);
      border: 4px solid var(--card);
      box-shadow: 0 0 0 1px var(--line-strong);
    }

    .del {
      align-self: flex-start;
      margin-top: 4px;
    }
  }
</style>
