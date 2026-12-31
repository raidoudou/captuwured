<script lang="ts">
  import { tick } from 'svelte'

  import Icon, { type IconName } from '../lib/Icon.svelte'
  import { t } from '../lib/i18n.svelte'
  import { PRESETS, SLIDER_MAX, fromSlider, presetLabel, step, toSlider, viewLabel, type View } from './view'

  // « Affichage »: the button of the command bar names the view; its panel
  // has the slider (top: the largest cards; bottom: the list, then the
  // details) and, beside it, the named points of the scale; under them,
  // whether the list is cut by game.
  let {
    view = $bindable(),
    grouped = $bindable(),
    canGroup = true,
  }: {
    view: View
    grouped: boolean
    /// Not on the page of one game nor of a session.
    canGroup?: boolean
  } = $props()

  let open = $state(false)
  let root: HTMLDivElement
  let slider = $state<HTMLInputElement>()

  const icon = (v: View): IconName => (v.mode === 'grid' ? 'tiles' : v.mode)

  let stops = $derived([
    ...PRESETS.map((p) => ({ label: presetLabel(p.preset), to: { mode: 'grid', size: p.size } as View })),
    { label: t('library.view.list'), to: { mode: 'list', size: view.size } as View },
    { label: t('library.view.details'), to: { mode: 'details', size: view.size } as View },
  ])
  let current = $derived(viewLabel(view))

  async function toggle() {
    open = !open
    if (open) {
      await tick()
      slider?.focus()
    }
  }

  function close(focusButton = false) {
    open = false
    if (focusButton) root.querySelector<HTMLButtonElement>('.dd')?.focus()
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === 'Escape' && open) {
      // Only the panel closes: the page would also clear the selection.
      event.preventDefault()
      event.stopPropagation()
      close(true)
    }
  }

  /// The arrows of the slider go one step along the scale (as Ctrl +
  /// wheel), with no dead zone around the list and the details. Up: larger.
  function sliderKey(event: KeyboardEvent) {
    const direction = { ArrowUp: 1, ArrowLeft: 1, ArrowDown: -1, ArrowRight: -1 }[event.key] as 1 | -1 | undefined
    if (!direction) return
    event.preventDefault()
    view = step(view, direction)
  }

  function outside(event: PointerEvent) {
    if (open && !root.contains(event.target as Node)) close()
  }
</script>

<svelte:window onpointerdown={outside} onblur={() => close()} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="view" data-part="view-menu" bind:this={root} onkeydown={keydown}>
  <button class="dd" data-part="view-menu-button" aria-expanded={open} aria-controls="view-panel" title={t('library.view.button')} onclick={toggle}>
    <Icon name={icon(view)} size={14} />{current}<Icon name="chev" size={12} />
  </button>
  {#if open}
    <!-- A panel anchored to its button, not modal: Escape and a click elsewhere close it. -->
    <div class="panel" data-part="view-menu-panel" id="view-panel" role="group" aria-label={t('library.view.title')}>
      <div class="stops" data-part="view-menu-stops">
        {#each stops as stop (stop.label)}
          {@const at = toSlider(stop.to) / SLIDER_MAX}
          <button
            class="stop"
            data-part="view-menu-stop"
            class:on={stop.label === current}
            style:top="calc({at} * (100% - 24px))"
            onclick={() => (view = stop.to)}
          >
            <Icon name={icon(stop.to)} size={14} />{stop.label}
          </button>
        {/each}
      </div>
      <input
        bind:this={slider}
        data-part="view-menu-slider"
        type="range"
        min="0"
        max={SLIDER_MAX}
        step="1"
        aria-label={t('library.view.size')}
        aria-valuetext={current}
        value={toSlider(view)}
        oninput={(e) => {
          view = fromSlider(Number(e.currentTarget.value), view)
          // A snap point (list, details) keeps the slider on it.
          e.currentTarget.value = String(toSlider(view))
        }}
        onkeydown={sliderKey}
      />
      {#if canGroup}
        <label class="group" data-part="view-menu-group">
          {t('library.view.grouped')}
          <input type="checkbox" role="switch" class="tg" bind:checked={grouped} />
        </label>
      {/if}
    </div>
  {/if}
</div>

<style>
  @layer base {
    .view {
      position: relative !important;
    }

    .panel {
      position: absolute !important;
    }

    .stops {
      position: relative !important;
    }

    .stop {
      position: absolute !important;
    }
  }

  @layer windows11 {

    .dd {
      height: 32px;
      display: flex;
      align-items: center;
      gap: 8px;
      padding: 0 10px 0 12px;
      background: var(--ctl);
      color: var(--tx);
      border: 1px solid var(--ctl-line);
      border-top-color: var(--ctl-top);
      border-bottom-color: var(--ctl-bottom);
      border-radius: var(--radius-ctl);
      font-size: 14px;
      white-space: nowrap;
    }

    .dd:hover,
    .dd[aria-expanded='true'] {
      background: var(--ctl-hover);
    }

    .dd:focus-visible,
    .stop:focus-visible {
      outline: 2px solid var(--tx);
      outline-offset: 1px;
    }

    .dd :global(.ic) {
      color: var(--mut);
    }

    .panel {
      z-index: 10;
      top: calc(100% + 6px);
      right: 0;
      display: grid;
      grid-template-columns: 190px 20px;
      gap: 10px;
      padding: 12px 10px 12px 6px;
      background: var(--menu);
      border: 1px solid var(--line);
      border-radius: var(--radius-card);
      box-shadow: var(--shadow-menu);
    }

    .stops {
      width: 190px;
      height: 240px;
    }

    .stop {
      left: 0;
      right: 0;
      height: 24px;
      display: flex;
      align-items: center;
      gap: 10px;
      padding: 0 8px;
      border-radius: var(--radius-ctl);
      color: var(--tx);
      font-size: 13px;
      white-space: nowrap;
      text-align: left;
    }

    .stop :global(.ic) {
      color: var(--mut);
    }

    .stop:hover,
    .stop:focus-visible {
      background: var(--hover);
    }

    /* The current view: as the chosen entry of a Windows 11 list. */
    .stop.on {
      background: var(--selected);
    }

    .stop.on::before {
      content: '';
      position: absolute;
      left: 0;
      top: 50%;
      height: 14px;
      margin-top: -7px;
      width: 3px;
      border-radius: 2px;
      background: var(--acc);
    }

    .group {
      grid-column: 1 / -1;
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      padding: 10px 0 0 8px;
      border-top: 1px solid var(--line);
      font-size: 13px;
    }

    input[type='range'] {
      writing-mode: vertical-lr;
      width: 20px;
      height: 240px;
      margin: 0;
      accent-color: var(--acc);
      cursor: pointer;
    }
  }
</style>
