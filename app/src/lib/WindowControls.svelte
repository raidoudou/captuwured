<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { onMount } from 'svelte'

  import { isTauri } from './api'
  import { t } from './i18n.svelte'

  // The buttons of the title bar the window draws itself: Minimize,
  // Maximize / Restore, Close, with the glyphs of Windows 11 (Segoe
  // Fluent Icons, Segoe MDL2 Assets on Windows 10). Closing destroys the
  // window, as its X did: the app stays in the notification area.
  let maximized = $state(false)

  const win = () => (isTauri() ? getCurrentWindow() : null)
  const warn = (what: string) => (e: unknown) => console.warn(`${what}:`, e)

  onMount(() => {
    const w = win()
    if (!w) return
    const update = () => {
      w.isMaximized()
        .then((m) => (maximized = m))
        .catch(warn('is_maximized'))
    }
    update()
    const unlisten = w.onResized(update)
    return () => void unlisten.then((stop) => stop())
  })
</script>

<div class="controls" data-part="window-controls">
  <button
    class="cb"
    data-part="window-button"
    data-state="min"
    title={t('frame.minimize')}
    aria-label={t('frame.minimize')}
    onclick={() => win()?.minimize().catch(warn('minimize'))}
  >
    <span aria-hidden="true">&#xE921;</span>
  </button>
  <button
    class="cb"
    data-part="window-button"
    data-state="max"
    title={maximized ? t('frame.restore') : t('frame.maximize')}
    aria-label={maximized ? t('frame.restore') : t('frame.maximize')}
    onclick={() => win()?.toggleMaximize().catch(warn('toggle_maximize'))}
  >
    <span aria-hidden="true">{maximized ? '' : ''}</span>
  </button>
  <button
    class="cb close"
    data-part="window-button"
    data-state="close"
    title={t('common.close')}
    aria-label={t('common.close')}
    onclick={() => win()?.close().catch(warn('close'))}
  >
    <span aria-hidden="true">&#xE8BB;</span>
  </button>
</div>

<style>
  @layer windows11 {
    .controls {
      display: flex;
      align-self: stretch;
    }

    .cb {
      width: 46px;
      height: 100%;
      display: grid;
      place-items: center;
      color: var(--tx);
      font-family: 'Segoe Fluent Icons', 'Segoe MDL2 Assets';
      font-size: 10px;
    }

    .cb:hover,
    .cb:focus-visible {
      background: var(--hover);
    }

    .cb.close:hover,
    .cb.close:focus-visible {
      background: var(--close-bg);
      color: var(--on-close);
    }
  }
</style>
