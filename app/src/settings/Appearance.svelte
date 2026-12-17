<script lang="ts">
  import { onMount } from 'svelte'

  import { addonsThemes, onAddonsChanged } from '../lib/api'
  import Icon from '../lib/Icon.svelte'
  import { t } from '../lib/i18n.svelte'
  import type { SettingsForm } from '../lib/settingsForm'
  import themeCss from '../lib/theme.css?raw'
  import type { ThemeChoice } from '../lib/types'
  import MiniApp from './MiniApp.svelte'
  import ThemeGrid from './ThemeGrid.svelte'
  import { families, selectedTile } from './themeGrid'

  // Appearance: the themes and the styles installed, as pictures (the
  // built-in ones and those of Add-ons; nothing of the store here). A theme
  // chosen shows at once and is saved with the page.
  let { form = $bindable() }: { form: SettingsForm } = $props()

  let addons = $state.raw<ThemeChoice[]>([])
  let list = $derived(families(themeCss, addons))
  /// The colours shown now, for the tile of the style.
  let shown = $derived.by(() => {
    const at = selectedTile(list, form.theme)
    const family = list[at?.index ?? 0]
    return (at?.mode === 'dark' ? family.modes.dark : family.modes.light) ?? family.modes.dark ?? family.modes.light
  })

  function read() {
    addonsThemes()
      .then((next) => (addons = next))
      .catch(() => (addons = []))
  }

  onMount(() => {
    read()
    // An add-on theme installed or removed meanwhile.
    const stop = onAddonsChanged(read)
    return () => void stop.then((unlisten) => unlisten())
  })
</script>

<h2 class="label" data-part="settings-group-title">{t('settings.appearance.theme')}</h2>
<ThemeGrid {list} bind:value={form.theme} />

<h2 class="label" data-part="settings-group-title">{t('settings.appearance.style')}</h2>
<div class="styles" role="radiogroup" aria-label={t('settings.appearance.style')} data-part="style-grid">
  <div class="tile on" data-part="style-tile">
    <button class="pick" role="radio" aria-checked="true" data-part="style-tile-pick">
      {#if shown}<MiniApp tokens={shown} />{/if}
      <span class="name" data-part="style-tile-name"
        >{t('settings.appearance.windows11')}<span class="check" data-part="style-tile-check"
          ><Icon name="check" size={12} /><span class="visually-hidden">{t('settings.appearance.chosen')}</span></span
        ></span
      >
    </button>
  </div>
</div>

<style>
  @layer windows11 {
    .label {
      margin: 4px 0 10px;
      font-size: 14px;
      font-weight: 600;
    }

    .label:not(:first-child) {
      margin-top: 24px;
    }

    .styles {
      display: grid;
      grid-template-columns: repeat(4, minmax(0, 1fr));
      gap: 12px;
    }

    .tile {
      padding: 8px;
      background: var(--card);
      border: 1px solid var(--acc);
      box-shadow: inset 0 0 0 1px var(--acc);
      border-radius: 6px;
    }

    .pick {
      width: 100%;
      display: flex;
      flex-direction: column;
      gap: 8px;
      padding: 0;
      border: 0;
      background: transparent;
      color: var(--tx);
      text-align: left;
      border-radius: var(--radius-ctl);
    }

    .pick:focus-visible {
      outline: 2px solid var(--acc);
      outline-offset: 2px;
    }

    .name {
      display: flex;
      align-items: center;
      font-size: 13px;
      font-weight: 600;
    }

    .check {
      margin-left: auto;
      color: var(--acc);
      display: inline-flex;
    }
  }
</style>
