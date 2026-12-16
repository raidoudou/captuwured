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
  let themes: { value: Theme; label: string }[] = $derived([
    { value: 'system', label: t('settings.general.theme.system') },
    { value: 'light', label: t('settings.general.theme.light') },
    { value: 'dark', label: t('settings.general.theme.dark') },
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
      const picked = await pickFolder('Dossier de la bibliothèque', shownDir)
      if (picked && !sameDir(picked, shownDir)) form = withLibraryDir(form, picked)
    } catch (e) {
      pickError = String(e)
    }
  }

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
  title="Dossier de la bibliothèque"
  description="Un sous-dossier par jeu y est créé."
  error={pickError}
>
  <input id="library-dir" class="fld path" readonly value={shownDir} aria-describedby="library-dir-d library-dir-e" />
  <button class="btn" onclick={browse}><Icon name="folder" size={14} />Parcourir</button>
  {#snippet below()}
    {#if dirChanged}
      <div class="move">
        <label class="check">
          <input type="checkbox" bind:checked={form.moveFiles} aria-describedby="move-files-d" />
          Déplacer les fichiers existants
        </label>
        <p id="move-files-d">
          {#if form.moveFiles}
            Après l'enregistrement, les clips et screenshots de <span class="dir">{currentDir}</span> sont déplacés un
            par un. Un fichier qui ne peut pas l'être reste dans l'ancien dossier.
          {:else}
            Sinon, les fichiers déjà enregistrés restent dans <span class="dir">{currentDir}</span> ; la bibliothèque
            continue de les afficher.
          {/if}
        </p>
        <button class="btn ghost" onclick={keepFolder}>Garder le dossier actuel</button>
      </div>
    {/if}
  {/snippet}
</Row>

<Row id="autostart" icon="power" title="Démarrer avec Windows" description="Captuwured démarre réduit dans la zone de notification.">
  <Toggle id="autostart" bind:checked={form.autostart} />
</Row>

<Row id="sound" icon="speaker" title="Son à chaque sauvegarde" description="Un son court quand un clip ou un screenshot est enregistré, ou échoue.">
  <Toggle id="sound" bind:checked={form.feedback_sound} />
</Row>

<Row id="clipboard" icon="clipboard" title="Copier les screenshots dans le presse-papier" description="Prêts à coller dans Discord.">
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
