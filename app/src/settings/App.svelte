<script lang="ts">
  import { onMount, tick, untrack } from 'svelte'

  import AppFrame, { type NavEntry } from '../lib/AppFrame.svelte'
  import type { IconName } from '../lib/Icon.svelte'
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
    openWindow,
    settingsReload,
    settingsGet,
    settingsReset,
    settingsSave,
    shareDestinations,
    shareSettings,
    type Unlisten,
  } from '../lib/api'
  import { fromForm, isDirty, rebase, toForm, validate, type SettingsForm } from '../lib/settingsForm'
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
  import ConfigError from './ConfigError.svelte'
  import Detection from './Detection.svelte'
  import General from './General.svelte'
  import Hotkeys from './Hotkeys.svelte'
  import MoveLibrary from './MoveLibrary.svelte'
  import Profiles from './Profiles.svelte'
  import Recording from './Recording.svelte'
  import Sharing from './Sharing.svelte'

  let {
    theme,
    initial,
  }: {
    /// The theme of the page (`startTheme` of `main.ts`).
    theme: { set(setting: Theme): void }
    /// `settings_get`, or why it failed.
    initial: SettingsView | string
  } = $props()

  /// Wait after the last change before asking the core for the estimate.
  const ESTIMATE_DELAY_MS = 250

  const SECTIONS: { id: string; label: string; icon: IconName; note?: string }[] = [
    { id: 'general', label: 'Général', icon: 'home' },
    { id: 'hotkeys', label: 'Raccourcis', icon: 'kbd', note: 'Ils fonctionnent aussi en jeu, même en plein écran.' },
    { id: 'recording', label: 'Enregistrement', icon: 'vid', note: 'Profil par défaut, hérité par tous les jeux.' },
    {
      id: 'games',
      label: 'Jeux et profils',
      icon: 'game',
      note: 'Chaque jeu hérite du profil par défaut ; seul ce qui est modifié change.',
    },
    { id: 'detection', label: 'Détection', icon: 'search' },
    { id: 'sharing', label: 'Partage', icon: 'share' },
  ]

  // The settings as the core gives them, as saved (form), as edited.
  let view = $state.raw<SettingsView | null>(null)
  let saved = $state.raw<SettingsForm | null>(null)
  let form = $state<SettingsForm | null>(null)
  /// `settings_get` failed (not a broken `config.toml`: that is `view.error`).
  let loadError = $state<string | null>(null)

  let errors = $derived(form ? validate(form) : {})
  let dirty = $derived(!!form && !!saved && isDirty(form, saved))
  let saving = $state(false)
  /// Not while `config.toml` waits to be read again (`stale`): the core
  /// would refuse.
  let canSave = $derived(dirty && !saving && !view?.stale && Object.keys(errors).length === 0)
  /// An action of the broken-file state is running.
  let busy = $state(false)
  let saveError = $state<string | null>(null)
  let actionError = $state<string | null>(null)
  let savedNotice = $state(false)

  let status = $state<EngineStatus | null>(null)
  let estimate = $state<number | null>(null)
  let move = $state<{ from: string | null; progress: MoveProgress | null; report: MoveReport | null } | null>(null)

  // Partage: whether each secret is saved, the uploaders, the destinations
  // usable now. Never a secret value.
  let share = $state.raw<ShareSettingsView | null>(null)
  let shareError = $state<string | null>(null)
  let configured = $state.raw<Record<string, boolean>>({})
  let shareToken = 0

  function loadShare() {
    const token = ++shareToken
    Promise.all([shareSettings(), shareDestinations()])
      .then(([next, destinations]) => {
        if (token !== shareToken) return
        share = next
        configured = Object.fromEntries(destinations.map((d) => [d.id, d.configured]))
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
    theme.set(form?.theme ?? view?.config?.ui.theme ?? 'system')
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
    form = form && saved && dirty ? rebase($state.snapshot(form), saved, next) : structuredClone(next)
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
    return () => subscriptions.forEach((s) => s.then((unlisten) => unlisten()))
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
      if (next.error) actionError = 'config.toml contient toujours une erreur.'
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

  // Sections: one page that scrolls; the navigation goes to a section and
  // follows the scrolling.

  async function goTo(id: string) {
    active = id
    const heading = document.getElementById(`section-${id}`)
    if (!heading) return
    const smooth = !matchMedia('(prefers-reduced-motion: reduce)').matches
    heading.scrollIntoView({ behavior: smooth ? 'smooth' : 'auto', block: 'start' })
    heading.focus({ preventScroll: true })
  }

  function scrolled() {
    if (!scroller) return
    const atEnd = scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 4
    let current = SECTIONS[0].id
    for (const section of SECTIONS) {
      const heading = document.getElementById(`section-${section.id}`)
      if (heading && heading.offsetTop - scroller.scrollTop <= 80) current = section.id
    }
    active = atEnd ? SECTIONS[SECTIONS.length - 1].id : current
  }

  function keydown(event: KeyboardEvent) {
    if ((event.key === 's' || event.key === 'S') && event.ctrlKey && !event.altKey) {
      event.preventDefault()
      void save()
    }
  }

  let nav = $derived<NavEntry[]>([
    ...(form
      ? SECTIONS.map((s) => ({ label: s.label, icon: s.icon, active: active === s.id, onclick: () => void goTo(s.id) }))
      : []),
    {
      label: 'Bibliothèque',
      icon: 'lib',
      bottom: true,
      onclick: () => void openWindow('library').catch((e) => (actionError = String(e))),
    },
    {
      label: 'Éditeur',
      icon: 'scissors',
      bottom: true,
      // No selection here: the editor as it is, empty when it was closed.
      onclick: () => void openWindow('editor').catch((e) => (actionError = String(e))),
    },
  ])

  let notices = $derived.by(() => {
    const list: Notice[] = []
    if (loadError) list.push({ key: 'load', tone: 'danger', title: 'Les réglages ne sont pas disponibles.', detail: loadError })
    if (view?.stale && !view.error)
      list.push({
        key: 'stale',
        tone: 'danger',
        title: "config.toml a été modifié en dehors de l'application.",
        text: "Rechargez-le pour reprendre ses réglages : rien ne peut être enregistré avant, et les modifications en cours ici seront perdues.",
        detail: view.config_file,
        action: { label: 'Recharger', run: () => void recover(settingsReload) },
      })
    if (saveError)
      list.push({
        key: 'save',
        tone: 'danger',
        // A French title, then the engine's own words.
        text: saveError,
        detail: 'Vos modifications sont toujours là : corrigez-les, puis enregistrez de nouveau.',
        dismiss: () => (saveError = null),
      })
    if (actionError) list.push({ key: 'action', tone: 'danger', text: actionError, dismiss: () => (actionError = null) })
    if (savedNotice && !dirty)
      list.push({ key: 'saved', tone: 'info', text: 'Réglages enregistrés.', dismiss: () => (savedNotice = false) })
    return list
  })
</script>

<svelte:window onkeydown={keydown} />

<AppFrame {nav}>
  <div class="ph">
    <h1 class="display" tabindex="-1" bind:this={title}>Réglages</h1>
    {#if form}
      {#if Object.keys(errors).length}
        <span class="state danger">Corrigez les champs en rouge</span>
      {:else if dirty}
        <span class="state">Modifications non enregistrées</span>
      {/if}
      <button class="btn ghost" disabled={!dirty || saving} onclick={discard}>Annuler les modifications</button>
      <button class="btn pri" disabled={!canSave} aria-busy={saving} onclick={save} title="Enregistrer (Ctrl+S)">
        {saving ? 'Enregistrement…' : 'Enregistrer'}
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
    <div class="scroll" bind:this={scroller} onscroll={scrolled}>
      <fieldset disabled={saving} aria-busy={saving}>
        <legend class="visually-hidden">Réglages</legend>
        {#each SECTIONS as section (section.id)}
          <section aria-labelledby="section-{section.id}">
            <h2 class="display" id="section-{section.id}" tabindex="-1">
              {section.label}{#if section.note}<small>{section.note}</small>{/if}
            </h2>
            {#if section.id === 'general'}
              <General bind:form savedDir={saved.library_dir} currentDir={view.library_dir} />
            {:else if section.id === 'hotkeys'}
              <Hotkeys bind:hotkeys={form.hotkeys} />
            {:else if section.id === 'recording'}
              <Recording bind:form {saved} {errors} {estimate} />
            {:else if section.id === 'games'}
              <Profiles
                base={view.config?.profile ?? {}}
                share={view.config?.share ?? null}
                uploaders={share?.uploaders.map((u) => u.name) ?? []}
                {status}
                ondefault={() => void goTo('recording')}
              />
            {:else if section.id === 'detection'}
              <Detection bind:exclude={form.exclude} />
            {:else}
              <Sharing
                bind:form={form.share}
                saved={saved.share}
                {errors}
                view={share}
                viewError={shareError}
                {configured}
                publicOk={view.config?.share.public_ok ?? []}
                onchanged={loadShare}
              />
            {/if}
          </section>
        {/each}
      </fieldset>
    </div>
  {/if}
</AppFrame>

<style>
  .ph {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 22px 32px 0;
  }

  h1 {
    margin: 0;
    font-size: 28px;
    line-height: 36px;
    flex: 1;
  }

  h1:focus,
  h2:focus {
    outline: 0;
  }

  .state {
    color: var(--mut);
    font-size: 13px;
  }

  .state.danger {
    color: var(--danger);
  }

  .scroll {
    position: relative;
    flex: 1;
    overflow: auto;
    padding: 0 32px 40px;
  }

  fieldset {
    margin: 0;
    padding: 0;
    border: 0;
    min-width: 0;
  }

  section {
    max-width: 920px;
    padding-top: 20px;
  }

  h2 {
    display: flex;
    align-items: baseline;
    gap: 12px;
    margin: 0 0 10px;
    font-size: 20px;
    line-height: 28px;
    scroll-margin-top: 12px;
  }

  h2 small {
    font: 400 13px "Segoe UI Variable Text", "Segoe UI", sans-serif;
    color: var(--mut);
  }
</style>
