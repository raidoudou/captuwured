<script lang="ts">
  import { onMount } from 'svelte'

  import { addonsStyles, addonsThemes, onAddonsChanged } from '../lib/api'
  import { t } from '../lib/i18n.svelte'
  import type { SettingsForm } from '../lib/settingsForm'
  import type { StyleControl } from '../lib/style'
  import themeCss from '../lib/theme.css?raw'
  import type { Style, StyleChoice, ThemeChoice } from '../lib/types'
  import StyleGrid from './StyleGrid.svelte'
  import StyleTrial from './StyleTrial.svelte'
  import ThemeGrid from './ThemeGrid.svelte'
  import { families, selectedTile } from './themeGrid'

  // Appearance: the themes and the styles installed, as pictures (the
  // built-in ones and those of Add-ons; nothing of the store here). A theme
  // chosen shows at once and is saved with the page. A style add-on is
  // tried first (15 s, then back), kept only by « Keep »; Windows 11 needs
  // no trial.
  let { form = $bindable(), style }: { form: SettingsForm; style: StyleControl } = $props()

  /// Styles are left out of this release; true brings the grid back.
  const SHOW_STYLES = false

  let addons = $state.raw<ThemeChoice[]>([])
  let styles = $state.raw<StyleChoice[]>([])
  /// The style add-on on trial, and the one before it.
  let trial = $state<{ previous: Style; next: Style; key: number } | null>(null)
  /// The style kept last, whose matching theme may be applied.
  let kept = $state<string | null>(null)
  let shownStyle = $derived(trial?.next ?? form.style)
  let matching = $derived(kept && !form.theme.startsWith(`addon:${kept}:`) ? addons.find((a) => a.id === kept) : undefined)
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
    addonsStyles()
      .then((next) => (styles = next))
      .catch(() => (styles = []))
  }

  function pick(next: Style) {
    kept = null
    if (next === 'windows11' || next === form.style) {
      // Safe, or already kept: no trial.
      if (trial) trial = null
      form.style = next
      void style.set(next)
      return
    }
    trial = { previous: trial?.previous ?? form.style, next, key: (trial?.key ?? 0) + 1 }
  }

  function ended(next: Style, kept_: boolean) {
    trial = null
    if (!kept_) return
    form.style = next
    kept = next.slice('addon:'.length)
  }

  /// The matching theme of the style kept: the mode of the theme shown if
  /// it has it, else its only one.
  function applyTheme() {
    if (!matching) return
    const at = selectedTile(list, form.theme)
    const dark = at?.mode ? at.mode === 'dark' : matchMedia('(prefers-color-scheme: dark)').matches
    const mode = (dark && matching.modes.dark) || !matching.modes.light ? 'dark' : 'light'
    form.theme = `addon:${matching.id}:${mode}`
    kept = null
  }

  onMount(() => {
    read()
    // An add-on theme or style installed or removed meanwhile.
    const stop = onAddonsChanged(read)
    return () => void stop.then((unlisten) => unlisten())
  })
</script>

<h2 class="label" data-part="settings-group-title">{t('settings.appearance.theme')}</h2>
<ThemeGrid {list} bind:value={form.theme} />

<!-- The style grid is hidden for this release (no style add-on yet). -->
{#if SHOW_STYLES}
  <h2 class="label" data-part="settings-group-title">{t('settings.appearance.style')}</h2>
  <StyleGrid choices={styles} value={shownStyle} tokens={shown ?? null} onpick={pick} />
  {#if matching}
    <button class="btn matching" data-part="style-theme" onclick={applyTheme}>{t('settings.appearance.style_theme')}</button>
  {/if}
  {#if trial}
    {#key trial.key}
      {@const tried = trial}
      <StyleTrial previous={tried.previous} next={tried.next} apply={(s) => void style.set(s)} onend={(k) => ended(tried.next, k)} />
    {/key}
  {/if}
{/if}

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

    .matching {
      margin-top: 12px;
    }
  }
</style>
