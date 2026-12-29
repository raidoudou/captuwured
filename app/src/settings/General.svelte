<script lang="ts">
  import { getContext, onMount } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import { appUpdate, checkAppUpdate, followAppUpdate, installAppUpdate } from '../main/appUpdate.svelte'
  import { ONBOARDING_CONTEXT, type OnboardingControl } from '../main/onboarding'
  import { diagnosticCopy, pickFolder, playsErase } from '../lib/api'
  import { languageOptions, t } from '../lib/i18n.svelte'
  import { withLibraryDir, type SettingsForm } from '../lib/settingsForm'
  import Select from '../lib/Select.svelte'
  import ErasePlayTime from './ErasePlayTime.svelte'
  import Row from './Row.svelte'
  import Toggle from './Toggle.svelte'

  // General: language, « Anti-UwU », library folder (and whether its files follow),
  // start with Windows, sound, clipboard, the other devices, the play time (kept or not, erased
  // at once) and the session shown after a game, the updates of the app (check
  // now, install), the update check at start (app and add-ons) and the
  // diagnostic to copy for a problem report.
  // The theme is in Appearance.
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

  // « Erase the play time… »: at once, whatever is not saved yet.
  let erasing = $state(false)
  let erased = $state(false)
  let eraseError = $state<string | null>(null)
  async function erasePlayTime() {
    eraseError = null
    erased = false
    try {
      await playsErase()
      erased = true
    } catch (e) {
      eraseError = String(e)
    }
  }

  // « Diagnostic »: what a problem report needs, in the clipboard.
  let diagnosticCopied = $state(false)
  let diagnosticError = $state<string | null>(null)
  async function copyDiagnostic() {
    diagnosticError = null
    diagnosticCopied = false
    try {
      await diagnosticCopy()
      diagnosticCopied = true
    } catch (e) {
      diagnosticError = String(e)
    }
  }

  /// The welcome screens of the window (none outside it).
  const welcome = getContext<OnboardingControl | undefined>(ONBOARDING_CONTEXT)

  // The version of the app: what the last check found.
  onMount(followAppUpdate)
  let updateText = $derived.by(() => {
    const found = appUpdate.found
    if (appUpdate.installing) return t('update.downloading')
    if (found) return t('settings.general.app_update.found', { version: found.version, current: found.current })
    if (appUpdate.check === 'checking') return t('settings.general.app_update.checking')
    if (appUpdate.check === 'latest') return t('settings.general.app_update.latest')
    return t('settings.general.app_update.description')
  })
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
  id="anti-uwu" icon="rename"
  title={t('settings.general.anti_uwu.title')}
  description={t('settings.general.anti_uwu.description')}
>
  <Toggle id="anti-uwu" bind:checked={form.antiUwu} />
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
      <div class="move" data-part="library-move-option">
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

<Row
  id="remote" icon="puzzle"
  title={t('settings.general.remote.title')}
  description={t('settings.general.remote.description')}
>
  <Toggle id="remote" bind:checked={form.remote} />
</Row>

<Row
  id="play-time" icon="sessions"
  title={t('settings.general.play_time.title')}
  description={erased ? t('settings.general.play_time.erased') : t('settings.general.play_time.description')}
  error={eraseError}
>
  <button class="btn" data-part="settings-play-time-erase" onclick={() => (erasing = true)}>{t('settings.general.play_time.erase')}</button>
  <Toggle id="play-time" bind:checked={form.playTime} />
</Row>
<p class="visually-hidden" role="status">{erased ? t('settings.general.play_time.erased') : ''}</p>

<Row
  id="session-notify" icon="info"
  title={t('settings.general.session_notify.title')}
  description={t('settings.general.session_notify.description')}
>
  <Toggle id="session-notify" bind:checked={form.sessionNotify} />
</Row>

<Row
  id="app-update" icon="retry"
  title={t('settings.general.app_update.title')}
  description={updateText}
  error={appUpdate.error}
>
  {#if appUpdate.found && !appUpdate.installing}
    <button id="app-update" class="btn pri" data-part="settings-update-install" onclick={() => void installAppUpdate()}
      >{t('update.install')}</button
    >
  {:else}
    <button
      id="app-update"
      class="btn"
      data-part="settings-update-check"
      disabled={appUpdate.check === 'checking' || appUpdate.installing}
      aria-busy={appUpdate.check === 'checking'}
      onclick={() => void checkAppUpdate()}>{t('settings.general.app_update.check')}</button
    >
  {/if}
</Row>

<Row
  id="addon-updates" icon="puzzle"
  title={t('settings.general.addon_updates.title')}
  description={t('settings.general.addon_updates.description')}
>
  <Toggle id="addon-updates" bind:checked={form.checkUpdates} />
</Row>

<Row
  id="diagnostic" icon="info"
  title={t('settings.general.diagnostic.title')}
  description={diagnosticCopied ? t('settings.general.diagnostic.copied') : t('settings.general.diagnostic.description')}
  error={diagnosticError}
>
  <button id="diagnostic" class="btn" aria-describedby="diagnostic-d diagnostic-e" onclick={() => void copyDiagnostic()}>
    <Icon name="clipboard" size={14} />{t('settings.general.diagnostic.button')}
  </button>
</Row>

{#if welcome}
  <Row
    id="welcome" icon="home"
    title={t('settings.general.welcome.title')}
    description={t('settings.general.welcome.description')}
  >
    <button id="welcome" class="btn" aria-describedby="welcome-d" onclick={() => welcome.open()}>
      {t('settings.general.welcome.button')}
    </button>
  </Row>
{/if}

{#if erasing}
  <ErasePlayTime onconfirm={() => void erasePlayTime()} onclose={() => (erasing = false)} />
{/if}

<style>
  @layer windows11 {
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
  }
</style>
