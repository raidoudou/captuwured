<script lang="ts">
  import { onMount, tick, untrack } from 'svelte'

  import type { NavEntry } from '../lib/AppFrame.svelte'
  import Icon, { type IconName } from '../lib/Icon.svelte'
  import Notices, { type Notice } from '../lib/Notices.svelte'
  import StatusBanner from '../lib/StatusBanner.svelte'
  import {
    bufferEstimate,
    engineStatus,
    onConfigChanged,
    onEngineStatus,
    onMoveDone,
    onMoveProgress,
    openConfigFile,
    settingsReload,
    settingsGet,
    settingsReset,
    settingsSave,
    shareSettings,
    type Unlisten,
  } from '../lib/api'
  import { t } from '../lib/i18n.svelte'
  import { fromForm, isDirty, rebase, toForm, validate, type SettingsForm } from '../lib/settingsForm'
  import type { StyleControl } from '../lib/style'
  import type {
    Config,
    EngineStatus,
    MoveProgress,
    MoveReport,
    ProfileOverrides,
    SettingsView,
    ShareSettingsView,
    Theme,
  } from '../lib/types'
  import Appearance from './Appearance.svelte'
  import Cleaning from './Cleaning.svelte'
  import ConfigError from './ConfigError.svelte'
  import Detection from './Detection.svelte'
  import General from './General.svelte'
  import Hotkeys from './Hotkeys.svelte'
  import MoveLibrary from './MoveLibrary.svelte'
  import Profiles from './Profiles.svelte'
  import Recording from './Recording.svelte'
  import Sharing from './Sharing.svelte'

  // The page of the settings, mounted while it is shown. Its sections are
  // the children of « Réglages » in the column (`sections`); `dirty` tells
  // the window that leaving would lose changes.
  let {
    theme,
    style,
    initial,
    sections = $bindable(null),
    dirty = $bindable(false),
  }: {
    /// The theme of the window (`startTheme` of `main.ts`).
    theme: { set(setting: Theme): void }
    /// The style of the window (`startStyle` of `main.ts`).
    style: StyleControl
    /// `settings_get`, or why it failed.
    initial: SettingsView | string
    sections?: NavEntry[] | null
    dirty?: boolean
  } = $props()

  /// Wait after the last change before asking the core for the estimate.
  const ESTIMATE_DELAY_MS = 250

  /// Labels and notes are getters: they follow a change of language.
  const SECTIONS: { id: string; label: string; icon: IconName; note?: string }[] = [
    {
      id: 'general',
      icon: 'home',
      get label() {
        return t('settings.section.general')
      },
    },
    {
      id: 'appearance',
      icon: 'palette',
      get label() {
        return t('settings.section.appearance')
      },
    },
    {
      id: 'hotkeys',
      icon: 'kbd',
      get label() {
        return t('settings.section.hotkeys')
      },
      get note() {
        return t('settings.section.hotkeys.note')
      },
    },
    {
      id: 'recording',
      icon: 'vid',
      get label() {
        return t('settings.section.recording')
      },
      get note() {
        return t('settings.section.recording.note')
      },
    },
    {
      id: 'games',
      icon: 'game',
      get label() {
        return t('settings.section.games')
      },
      get note() {
        return t('settings.section.games.note')
      },
    },
    {
      id: 'cleaning',
      icon: 'trash',
      get label() {
        return t('settings.section.cleaning')
      },
    },
    {
      id: 'detection',
      icon: 'search',
      get label() {
        return t('settings.section.detection')
      },
    },
    {
      id: 'sharing',
      icon: 'share',
      get label() {
        return t('settings.section.sharing')
      },
    },
  ]

  // The settings as the core gives them, as saved (form), as edited.
  let view = $state.raw<SettingsView | null>(null)
  let saved = $state.raw<SettingsForm | null>(null)
  let form = $state<SettingsForm | null>(null)
  /// `settings_get` failed (not a broken `config.toml`: that is `view.error`).
  let loadError = $state<string | null>(null)

  let errors = $derived(form ? validate(form) : {})
  let changed = $derived(!!form && !!saved && isDirty(form, saved))
  $effect(() => {
    dirty = changed
  })
  let saving = $state(false)
  /// Not while `config.toml` waits to be read again (`stale`): the core
  /// would refuse.
  let canSave = $derived(changed && !saving && !view?.stale && Object.keys(errors).length === 0)
  /// An action of the broken-file state is running.
  let busy = $state(false)
  let saveError = $state<string | null>(null)
  let actionError = $state<string | null>(null)
  let savedNotice = $state(false)

  let status = $state<EngineStatus | null>(null)
  let estimate = $state<number | null>(null)
  let move = $state<{ from: string | null; progress: MoveProgress | null; report: MoveReport | null } | null>(null)

  // Partage: whether each secret is saved (field by field for the
  // uploaders), the uploaders. Never a secret value.
  let share = $state.raw<ShareSettingsView | null>(null)
  let shareError = $state<string | null>(null)
  let shareToken = 0

  function loadShare() {
    const token = ++shareToken
    shareSettings()
      .then((next) => {
        if (token !== shareToken) return
        share = next
        shareError = null
      })
      .catch((e) => token === shareToken && (shareError = String(e)))
  }

  let active = $state(SECTIONS[0].id)
  let scroller = $state<HTMLElement>()
  let title = $state<HTMLElement>()

  function adopt(next: SettingsView) {
    view = next
    saved = next.config ? toForm(next.config, next.autostart) : null
    form = saved ? structuredClone(saved) : null
  }

  // Read once: the page then follows the commands and `config-changed`.
  const first = untrack(() => initial)
  if (typeof first === 'string') loadError = first
  else adopt(first)

  /// Two spellings of the same folder.
  const sameDir = (a: string, b: string) => a.replace(/[\\/]+$/, '').toLowerCase() === b.replace(/[\\/]+$/, '').toLowerCase()

  // The theme picked shows at once (saved, it reaches the other windows).
  $effect(() => {
    theme.set(form?.theme ?? view?.config?.ui.theme ?? 'auto')
  })

  // The style kept (after its trial) or put back by « Discard » likewise.
  $effect(() => {
    void style.set(form?.style ?? view?.config?.ui.style ?? 'windows11')
  })

  // The memory of the buffer with the settings of the form.
  // Only the default profile counts: the text of what would be written,
  // which changes only with it (the effect does not run for a hotkey).
  let estimated = $derived.by(() => {
    const base = view?.config
    if (!form || !base || Object.keys(errors).length) return null
    return JSON.stringify(fromForm($state.snapshot(form), base).profile)
  })
  let estimateToken = 0
  $effect(() => {
    if (estimated === null) return
    const profile = JSON.parse(estimated) as ProfileOverrides
    const token = ++estimateToken
    const timer = setTimeout(() => {
      bufferEstimate(profile)
        .then((bytes) => token === estimateToken && (estimate = bytes))
        .catch(() => token === estimateToken && (estimate = null))
    }, ESTIMATE_DELAY_MS)
    return () => clearTimeout(timer)
  })

  /// Saved here or elsewhere: the form follows. Being edited, it keeps the
  /// edits, put on the new settings (`rebase`). The view is read again for
  /// what the event does not carry (folder in use, file, autostart).
  function configChanged(config: Config) {
    if (!view) return
    // The core took these settings from the file or wrote them to it.
    view = { ...view, config, error: null, stale: false }
    const next = toForm(config, saved?.autostart ?? view.autostart)
    form = form && saved && changed ? rebase($state.snapshot(form), saved, next) : structuredClone(next)
    saved = next
    // The address, the warnings accepted: what is usable may have changed.
    loadShare()
    settingsGet()
      .then((fresh) => {
        if (fresh.config && JSON.stringify(fresh.config) === JSON.stringify(view?.config)) view = fresh
      })
      .catch(() => {})
  }

  onMount(() => {
    const subscriptions: Promise<Unlisten>[] = [
      onEngineStatus((next) => (status = next)),
      onConfigChanged(configChanged),
      onMoveProgress((progress) => (move = { from: move?.from ?? null, progress, report: null })),
      onMoveDone((report) => (move = { from: move?.from ?? null, progress: move?.progress ?? null, report })),
    ]
    engineStatus()
      .then((next) => (status = next))
      .catch(() => {})
    loadShare()
    return () => {
      subscriptions.forEach((s) => s.then((unlisten) => unlisten()))
      // A theme tried but not saved goes away with the page.
      theme.set(view?.config?.ui.theme ?? 'auto')
      // A style tried but not saved likewise.
      void style.set(view?.config?.ui.style ?? 'windows11')
    }
  })

  async function save() {
    if (!form || !saved || !view?.config || !canSave) return
    const edited = $state.snapshot(form)
    const config = fromForm(edited, view.config)
    const from = view.library_dir
    const moveFiles = edited.moveFiles && !sameDir(config.library_dir ?? from, from)
    saving = true
    saveError = null
    savedNotice = false
    // The progress may come before the answer. A move already running keeps
    // its panel (this save will be refused).
    const running = !!move && !move.report
    const opened = moveFiles && !running
    if (opened) move = { from, progress: null, report: null }
    try {
      adopt(await settingsSave(config, edited.autostart, moveFiles))
      savedNotice = true
    } catch (e) {
      // Refused (by the engine, or while the library moves): the form stays
      // as it is, to be fixed.
      saveError = String(e)
      if (opened && !move?.progress) move = null
      // Refused because `config.toml` was changed by hand meanwhile: the
      // notice that offers to read it again.
      settingsGet()
        .then((fresh) => {
          if (!view || !fresh.stale) return
          view = { ...view, stale: true }
          saveError = null
        })
        .catch(() => {})
    } finally {
      saving = false
    }
  }

  function discard() {
    if (saved) form = structuredClone(saved)
    saveError = null
  }

  /// The ways out of a broken `config.toml`, and of one changed by hand
  /// (« Recharger »: the form takes the settings of the file).
  async function recover(action: () => Promise<SettingsView>) {
    if (busy) return
    busy = true
    actionError = null
    saveError = null
    savedNotice = false
    try {
      const next = await action()
      adopt(next)
      if (next.error) actionError = t('settings.error.still_broken')
      else {
        await tick()
        title?.focus()
      }
    } catch (e) {
      actionError = String(e)
    } finally {
      busy = false
    }
  }

  async function openFile() {
    actionError = null
    try {
      await openConfigFile()
    } catch (e) {
      actionError = String(e)
    }
  }

  // Sections: as in the Settings of Windows 11, one section at a time, its
  // name after « Réglages » in the title (a breadcrumb). The form is one:
  // what is edited in a section stays while another is shown.

  /// The fields of Partage; every other field checked is in Enregistrement.
  const SHARE_FIELDS = ['fireshare_url', 'discord_limit_mib', 'upload_limit_mbps']

  /// The section that holds the first field in error.
  let errorSection = $derived.by(() => {
    const keys = Object.keys(errors)
    if (!keys.length) return null
    return keys.every((key) => SHARE_FIELDS.includes(key)) ? 'sharing' : 'recording'
  })

  let current = $derived(SECTIONS.find((s) => s.id === active) ?? SECTIONS[0])

  async function goTo(id: string) {
    active = id
    await tick()
    scroller?.scrollTo({ top: 0 })
    title?.focus({ preventScroll: true })
  }

  function keydown(event: KeyboardEvent) {
    if ((event.key === 's' || event.key === 'S') && event.ctrlKey && !event.altKey) {
      event.preventDefault()
      void save()
    }
  }

  $effect(() => {
    sections = form
      ? SECTIONS.map((s) => ({ label: s.label, icon: s.icon, active: active === s.id, onclick: () => void goTo(s.id) }))
      : null
  })

  let notices = $derived.by(() => {
    const list: Notice[] = []
    if (loadError) list.push({ key: 'load', tone: 'danger', title: t('settings.notice.unavailable'), detail: loadError })
    if (view?.stale && !view.error)
      list.push({
        key: 'stale',
        tone: 'danger',
        title: t('settings.notice.stale.title'),
        text: t('settings.notice.stale.text'),
        detail: view.config_file,
        action: { label: t('settings.notice.reload'), run: () => void recover(settingsReload) },
      })
    if (saveError)
      list.push({
        key: 'save',
        tone: 'danger',
        // The engine's own words, then what to do.
        text: saveError,
        detail: t('settings.notice.save_detail'),
        dismiss: () => (saveError = null),
      })
    if (actionError) list.push({ key: 'action', tone: 'danger', text: actionError, dismiss: () => (actionError = null) })
    if (savedNotice && !changed)
      list.push({ key: 'saved', tone: 'info', text: t('settings.notice.saved'), dismiss: () => (savedNotice = false) })
    return list
  })
</script>

<svelte:window onkeydown={keydown} />

<div class="page" data-part="settings">
  <div class="ph" data-part="settings-header">
    <h1 class="display" tabindex="-1" bind:this={title} data-part="settings-title">
      {#if form && saved && view && !view.error}
        <span class="crumb" data-part="settings-crumb">{t('settings.title')}</span><span class="sep" aria-hidden="true" data-part="settings-crumb-sep"
          ><Icon name="chevr" size={16} /></span
        ><span data-part="settings-section-title">{current.label}</span>
      {:else}
        {t('settings.title')}
      {/if}
    </h1>
    {#if form}
      {#if errorSection}
        {#if errorSection !== active}
          <button class="state danger link" onclick={() => void goTo(errorSection!)} data-part="settings-status">
            {t('settings.status.invalid_in', { section: SECTIONS.find((s) => s.id === errorSection)?.label ?? '' })}
          </button>
        {:else}
          <span class="state danger" data-part="settings-status">{t('settings.status.invalid')}</span>
        {/if}
      {:else if changed}
        <span class="state" data-part="settings-status">{t('settings.status.dirty')}</span>
      {/if}
      <button class="btn ghost" disabled={!changed || saving} onclick={discard} data-part="settings-discard">{t('settings.discard')}</button>
      <button
        class="btn pri"
        data-part="settings-save"
        disabled={!canSave}
        aria-busy={saving}
        onclick={save}
        title={t('common.with_shortcut', { label: t('settings.save'), shortcut: 'Ctrl+S' })}
      >
        {saving ? t('settings.saving') : t('settings.save')}
      </button>
    {/if}
  </div>

  <StatusBanner {status} hotkeys={view?.config?.hotkeys ?? null} />
  <Notices {notices} />
  {#if move}
    <MoveLibrary progress={move.progress} report={move.report} from={move.from} onclose={() => (move = null)} />
  {/if}

  {#if view?.error}
    <ConfigError
      error={view.error}
      configFile={view.config_file}
      {busy}
      onopen={openFile}
      onreload={() => recover(settingsReload)}
      onreset={() => recover(settingsReset)}
    />
  {:else if form && saved && view}
    <div class="scroll" bind:this={scroller} data-part="settings-scroll">
      <fieldset disabled={saving} aria-busy={saving} data-part="settings-form">
        <legend class="visually-hidden">{t('settings.title')}</legend>
        {#each [current] as section (section.id)}
          <section aria-label={section.label} data-part="settings-section">
            {#if section.note}<p class="lead" data-part="settings-section-note">{section.note}</p>{/if}
            {#if section.id === 'general'}
              <General bind:form savedDir={saved.library_dir} currentDir={view.library_dir} />
            {:else if section.id === 'appearance'}
              <Appearance bind:form {style} />
            {:else if section.id === 'hotkeys'}
              <Hotkeys bind:hotkeys={form.hotkeys} />
            {:else if section.id === 'recording'}
              <Recording bind:form {saved} {errors} {estimate} />
            {:else if section.id === 'games'}
              <Profiles base={view.config?.profile ?? {}} ondefault={() => void goTo('recording')} />
            {:else if section.id === 'cleaning'}
              <Cleaning bind:rules={form.cleaning} />
            {:else if section.id === 'detection'}
              <Detection bind:exclude={form.exclude} />
            {:else}
              <Sharing
                bind:form={form.share}
                saved={saved.share}
                {errors}
                view={share}
                viewError={shareError}
                publicOk={view.config?.share.public_ok ?? []}
                onchanged={loadShare}
              />
            {/if}
          </section>
        {/each}
      </fieldset>
    </div>
  {/if}
</div>

<style>
  @layer base {
    .scroll {
      overflow: auto !important;
    }
  }

  @layer windows11 {
    .page {
      flex: 1;
      min-height: 0;
      display: flex;
      flex-direction: column;
    }

    .ph {
      display: flex;
      align-items: center;
      gap: 12px;
      padding: 22px 32px 0;
    }

    /* The breadcrumb of Windows 11: the parent in the secondary colour, a
       chevron, the section. */
    h1 {
      display: flex;
      align-items: center;
      gap: 12px;
      margin: 0;
      font-size: 28px;
      line-height: 36px;
      flex: 1;
      min-width: 0;
    }

    .crumb {
      color: var(--mut);
    }

    .sep {
      display: flex;
      color: var(--mut);
    }

    h1:focus {
      outline: 0;
    }

    .state {
      color: var(--mut);
      font-size: 13px;
    }

    .state.danger {
      color: var(--danger);
    }

    .state.link {
      text-decoration: underline;
    }

    .scroll {
      position: relative;
      flex: 1;
      padding: 0 32px 40px;
    }

    fieldset {
      margin: 0;
      padding: 0;
      border: 0;
      min-width: 0;
    }

    section {
      max-width: 1000px;
      padding-top: 20px;
    }

    .lead {
      margin: 0 0 12px;
      color: var(--tx);
    }
  }
</style>
