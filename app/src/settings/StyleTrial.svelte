<script lang="ts">
  import { onMount } from 'svelte'

  import { t } from '../lib/i18n.svelte'
  import { startTrial } from '../lib/styleTrial'
  import type { Style } from '../lib/types'

  // A style add-on tried: shown at once, back to the one before after 15 s
  // without an answer. The banner is the way out a style must not hide:
  // its look is in `@layer base`, `!important`, out of any style's reach.
  // « Go back » has the focus: Enter on a style that blurs the screen undoes it.
  let {
    previous,
    next,
    apply,
    onend,
  }: {
    previous: Style
    next: Style
    apply: (style: Style) => void
    onend: (kept: boolean) => void
  } = $props()

  let left = $state(15)
  let back: HTMLButtonElement
  let trial: ReturnType<typeof startTrial> | null = null

  onMount(() => {
    trial = startTrial({ previous, next, apply, onEnd: onend })
    left = trial.secondsLeft()
    const tick = setInterval(() => (left = trial?.secondsLeft() ?? 0), 250)
    back.focus()
    return () => {
      clearInterval(tick)
      trial?.dispose()
    }
  })
</script>

<div class="trial" role="region" aria-labelledby="style-trial-text" data-part="style-trial">
  <span id="style-trial-text" class="text" aria-live="polite">{t('settings.appearance.style_trial', { n: left })}</span>
  <button class="keep" onclick={() => trial?.keep()}>{t('settings.appearance.style_keep')}</button>
  <button class="back" bind:this={back} onclick={() => trial?.goBack()}>{t('settings.appearance.style_go_back')}</button>
</div>

<style>
  /* Every value fixed: a style may not move, hide or dress the way out. */
  @layer base {
    .trial {
      all: revert !important;
      position: fixed !important;
      left: 50% !important;
      bottom: 24px !important;
      transform: translateX(-50%) !important;
      z-index: 2147483647 !important;
      display: flex !important;
      align-items: center !important;
      gap: 12px !important;
      margin: 0 !important;
      padding: 12px 16px !important;
      visibility: visible !important;
      opacity: 1 !important;
      pointer-events: auto !important;
      background: var(--dialog) !important;
      color: var(--tx) !important;
      border: 1px solid var(--line-strong) !important;
      border-radius: 8px !important;
      box-shadow: var(--shadow-menu) !important;
      font: 14px/20px 'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif !important;
      filter: none !important;
      clip-path: none !important;
    }

    .text {
      all: revert !important;
      color: var(--tx) !important;
      font: inherit !important;
      white-space: nowrap !important;
    }

    .keep,
    .back {
      all: revert !important;
      display: inline-block !important;
      visibility: visible !important;
      opacity: 1 !important;
      min-width: 88px !important;
      height: 32px !important;
      padding: 0 12px !important;
      font: inherit !important;
      border-radius: 4px !important;
      cursor: default !important;
      pointer-events: auto !important;
    }

    .keep {
      background: var(--ctl) !important;
      color: var(--tx) !important;
      border: 1px solid var(--ctl-line) !important;
    }

    .back {
      background: var(--acc) !important;
      color: var(--on-acc) !important;
      border: 1px solid var(--acc) !important;
    }

    .keep:focus-visible,
    .back:focus-visible {
      outline: 2px solid var(--tx) !important;
      outline-offset: 2px !important;
    }
  }
</style>
