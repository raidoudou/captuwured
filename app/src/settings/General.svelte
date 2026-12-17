<script lang="ts">
  import Icon from '../lib/Icon.svelte'
  import { pickFolder } from '../lib/api'
  import { languageOptions, t } from '../lib/i18n.svelte'
  import { withLibraryDir, type SettingsForm } from '../lib/settingsForm'
  import type { Theme } from '../lib/types'
  import Select from '../lib/Select.svelte'
  import Row from './Row.svelte'
  import Toggle from './Toggle.svelte'

  // General: language, theme, library folder (and whether its files
  // follow), start with Windows, sound, clipboard.
  let {
    form = $bindable(),
    savedDir,
    currentDir,
  }: {
    form: SettingsForm
    /// `library_dir` as saved (`null`: the default folder).
    savedDir: string | null
    /// The folder in use, as the core resolves it.
    currentDir: string
  } = $props()

  // In the component, not at module load: the labels follow the language.
  // The four themes the app ships (`auto`, not chosen yet, is not one: the
  // app chooses it at its first launch).
  let themes: { value: Theme; label: string }[] = $derived([
    { value: 'captuwured-light', label: t('settings.general.theme.captuwured_light') },
    { value: 'captuwured-dark', label: t('settings.general.theme.captuwured_dark') },
    { value: 'system-light', label: t('settings.general.theme.system_light') },
    { value: 'system-dark', label: t('settings.general.theme.system_dark') },
  ])
  let languages = $derived(languageOptions(form.language))

  /// Two spellings of the same folder.
  const sameDir = (a: string, b: string) => a.replace(/[\\/]+$/, '').toLowerCase() === b.replace(/[\\/]+$/, '').toLowerCase()

  let shownDir = $derived(form.library_dir ?? currentDir)
  let dirChanged = $derived(!sameDir(shownDir, currentDir))
  let pickError = $state<string | null>(null)

  async function browse() {
    pickError = null
    try {
      const picked = await pickFolder(t('settings.general.library.title'), shownDir)
      if (picked && !sameDir(picked, shownDir)) form = withLibraryDir(form, picked)
    } catch (e) {
      pickError = String(e)
    }
  }

  /// The text of `key` cut around its `{folder}`, to show the folder apart.
  function aroundFolder(key: string): [string, string] {
    const [before, after = ''] = t(key, { folder: '\u0000' }).split('\u0000')
    return [before, after]
  }
  let moveText = $derived(
    aroundFolder(form.moveFiles ? 'settings.general.library.move_on' : 'settings.general.library.move_off'),
  )

  function keepFolder() {
    form = { ...form, library_dir: savedDir, moveFiles: false }
  }
</script>

<Row
  id="language"
  icon="globe"
  title={t('settings.general.language.title')}
  description={t('settings.general.language.description')}
>
  <Select id="language" class="choice" bind:value={form.language} options={languages} describedby="language-d language-e" />
</Row>

<Row
  id="theme"
  icon="palette"
  title={t('settings.general.theme.title')}
  description={t('settings.general.theme.description')}
>
  <Select id="theme" class="choice" bind:value={form.theme} options={themes} describedby="theme-d theme-e" />
</Row>

<Row
  id="library-dir"
  icon="folder"
  title={t('settings.general.library.title')}
  description={t('settings.general.library.description')}
  error={pickError}
>
  <input id="library-dir" class="fld path" readonly value={shownDir} aria-describedby="library-dir-d library-dir-e" />
  <button class="btn" onclick={browse}><Icon name="folder" size={14} />{t('settings.general.library.browse')}</button>
  {#snippet below()}
    {#if dirChanged}
      <div class="move">
        <label class="check">
          <input type="checkbox" bind:checked={form.moveFiles} aria-describedby="move-files-d" />
          {t('settings.general.library.move')}
        </label>
        <p id="move-files-d">{moveText[0]}<span class="dir">{currentDir}</span>{moveText[1]}</p>
        <button class="btn ghost" onclick={keepFolder}>{t('settings.general.library.keep')}</button>
      </div>
    {/if}
  {/snippet}
</Row>

<Row
  id="autostart" icon="power"
  title={t('settings.general.autostart.title')}
  description={t('settings.general.autostart.description')}
>
  <Toggle id="autostart" bind:checked={form.autostart} />
</Row>

<Row
  id="sound" icon="speaker"
  title={t('settings.general.sound.title')}
  description={t('settings.general.sound.description')}
>
  <Toggle id="sound" bind:checked={form.feedback_sound} />
</Row>

<Row
  id="clipboard" icon="clipboard"
  title={t('settings.general.clipboard.title')}
  description={t('settings.general.clipboard.description')}
>
  <Toggle id="clipboard" bind:checked={form.clipboard} />
</Row>

<style>
  :global(.sel.choice) {
    min-width: 160px;
  }

  .path {
    width: 340px;
    text-overflow: ellipsis;
  }

  .move {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 4px 16px;
    align-items: center;
    margin-top: 8px;
    padding: 10px 14px;
    background: var(--sub);
    border: 1px solid var(--line);
    border-radius: 5px;
    font-size: 13.5px;
  }

  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
  }

  .check input {
    width: 16px;
    height: 16px;
    margin: 0;
    accent-color: var(--acc);
  }

  p {
    grid-column: 1;
    margin: 0 0 0 24px;
    color: var(--mut);
    font-size: 12.5px;
  }

  .move .btn {
    grid-column: 2;
    grid-row: 1 / span 2;
  }

  .dir {
    color: var(--tx);
    word-break: break-all;
  }
</style>
