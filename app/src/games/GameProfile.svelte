<script lang="ts">
  import { onMount } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import {
    engineStatus,
    onConfigChanged,
    onEngineStatus,
    pickExe,
    profileAdd,
    profileDelete,
    profileSave,
    profilesList,
    settingsGet,
    shareSettings,
    type Unlisten,
  } from '../lib/api'
  import { t } from '../lib/i18n.svelte'
  import { displayName, findProfile, sameOverrides } from '../lib/profileForm'
  import type { EngineStatus, GameProfile, GameTile, ProfileOverrides, ShareConfig } from '../lib/types'
  import ProfileEditor, { type ProfileDraft } from '../settings/ProfileEditor.svelte'
  import { gameLabel, isDesktop } from './tiles'

  // The tab Profil of the page of a game: its profile (`ProfileEditor`), or,
  // without one, the way to make it. Saved on its own, as in the settings:
  // the engine reads the file again by itself. `dirty`: edits not saved
  // (the Shell asks before leaving them). `onchanged`: the profile was
  // made or deleted (the tile changes).
  let {
    tile,
    dirty = $bindable(false),
    onchanged,
  }: { tile: GameTile; dirty?: boolean; onchanged: () => void } = $props()

  let base = $state.raw<ProfileOverrides>({})
  let share = $state.raw<ShareConfig | null>(null)
  let uploaders = $state.raw<string[]>([])
  let profiles = $state.raw<GameProfile[] | null>(null)
  let status = $state<EngineStatus | null>(null)
  let loadError = $state<string | null>(null)

  let draft = $state<ProfileDraft | null>(null)
  let saving = $state(false)
  let deleting = $state(false)
  let creating = $state(false)
  let saved = $state(false)
  let error = $state<string | null>(null)
  let deleteError = $state<string | null>(null)
  let createError = $state<string | null>(null)
  let confirming = $state(false)

  let profile = $derived(profiles ? findProfile(profiles, tile.exe) : undefined)
  let current = $derived(!!profile && status?.game_exe?.toLowerCase() === profile.exe.toLowerCase())
  const fresh = (p: GameProfile): ProfileDraft => ({ name: p.name ?? '', overrides: structuredClone(p.overrides) })

  $effect(() => {
    dirty =
      !!profile &&
      !!draft &&
      (draft.name.trim() !== (profile.name ?? '') || !sameOverrides($state.snapshot(draft.overrides), profile.overrides))
  })

  // A new profile (another game, or made here): a fresh draft.
  let draftOf: string | null = null
  $effect(() => {
    const key = profile?.exe.toLowerCase() ?? null
    if (key === draftOf) return
    draftOf = key
    draft = profile ? fresh(profile) : null
  })

  async function loadSettings() {
    const view = await settingsGet()
    base = view.config?.profile ?? {}
    share = view.config?.share ?? null
  }

  async function load() {
    try {
      const [view] = await Promise.all([profilesList(), loadSettings()])
      profiles = view.profiles
      loadError = null
    } catch (e) {
      loadError = String(e)
    }
    shareSettings()
      .then((next) => (uploaders = next.uploaders.map((u) => u.name)))
      .catch(() => {})
  }

  onMount(() => {
    const subscriptions: Promise<Unlisten>[] = [
      onEngineStatus((next) => (status = next)),
      onConfigChanged((config) => {
        base = config.profile
        share = config.share
      }),
    ]
    engineStatus()
      .then((next) => (status = next))
      .catch(() => {})
    void load()
    return () => subscriptions.forEach((s) => s.then((unlisten) => unlisten()))
  })

  async function save() {
    if (!profile || !draft || saving || deleting) return
    saving = true
    saved = false
    error = null
    deleteError = null
    // Read before `profiles` changes: `profile` is derived from it.
    const before = profile.name ?? ''
    try {
      const next = await profileSave({ ...profile, name: draft.name.trim() || null, overrides: $state.snapshot(draft.overrides) })
      profiles = (profiles ?? []).map((p) => (p.exe.toLowerCase() === next.exe.toLowerCase() ? next : p))
      draft = fresh(next)
      saved = true
      // A new name renames the tile of a game with no media: it follows.
      if ((next.name ?? '') !== before) onchanged()
    } catch (e) {
      error = String(e)
    } finally {
      saving = false
    }
  }

  function discard() {
    if (profile) draft = fresh(profile)
    error = null
  }

  async function remove() {
    if (!profile || saving || deleting) return
    confirming = false
    deleting = true
    deleteError = null
    try {
      await profileDelete(profile.exe)
      await load()
      onchanged()
    } catch (e) {
      deleteError = String(e)
    } finally {
      deleting = false
    }
  }

  async function create() {
    createError = null
    try {
      const exe = await pickExe(t('games.pick_exe_of', { game: gameLabel(tile.game) }))
      if (!exe) return
      creating = true
      // Named after the folder: the tile finds its profile whatever the
      // executable is called.
      const made = await profileAdd(exe, tile.game)
      profiles = [...(profiles ?? []), made]
      onchanged()
    } catch (e) {
      createError = String(e)
    } finally {
      creating = false
    }
  }

  function modal(dialog: HTMLDialogElement) {
    dialog.showModal()
    dialog.querySelector<HTMLButtonElement>('[data-cancel]')?.focus()
  }
</script>

<div class="scroll" data-part="game-profile">
  <div class="body" data-part="game-profile-body">
    {#if loadError}
      <div class="msg danger" data-part="game-profile-error" role="alert">
        <Icon name="warn" size={14} />
        <span class="grow"><b>{t('games.profile.unavailable')}</b> <span class="detail">{loadError}</span></span>
        <button class="btn" onclick={load}>{t('common.retry')}</button>
      </div>
    {:else if !profiles}
      <p class="muted" data-part="game-profile-message" role="status">{t('games.profile.loading')}</p>
    {:else if profile && draft}
      <p class="lead" data-part="game-profile-lead">
        {t('games.profile.lead')}
      </p>
      <ProfileEditor
        uid="game-profile"
        {profile}
        {base}
        {share}
        {uploaders}
        bind:draft
        {dirty}
        {current}
        {saving}
        busy={saving || deleting}
        saved={saved && !dirty}
        {error}
        {deleteError}
        onsave={save}
        ondiscard={discard}
        ondelete={() => (confirming = true)}
      />
    {:else if isDesktop(tile.game)}
      <div class="none" data-part="game-profile-empty">
        <Icon name="monitor" size={32} weight={1.2} />
        <h2 class="display" data-part="game-profile-empty-title">{t('games.profile.desktop.title')}</h2>
        <p data-part="game-profile-empty-text">{t('games.profile.desktop.text')}</p>
      </div>
    {:else}
      <div class="none" data-part="game-profile-empty">
        <Icon name="gear" size={32} weight={1.2} />
        <h2 class="display" data-part="game-profile-empty-title">{t('games.profile.none.title')}</h2>
        <p data-part="game-profile-empty-text">{t('games.profile.none.text')}</p>
        <button class="btn pri" data-part="game-profile-create" disabled={creating} aria-busy={creating} onclick={create}
          ><Icon name="folder" size={14} />{creating ? t('games.profile.creating') : t('games.profile.create')}</button
        >
        <p class="err" data-part="game-profile-create-error" aria-live="polite">{#if createError}<Icon name="warn" size={13} />{createError}{/if}</p>
      </div>
    {/if}
  </div>
</div>

{#if confirming && profile}
  {@const target = profile}
  <dialog
    data-part="dialog"
    use:modal
    oncancel={(e) => {
      e.preventDefault()
      confirming = false
    }}
    onclose={() => (confirming = false)}
    aria-labelledby="gpdel-t"
    aria-describedby="gpdel-d"
  >
    <h2 id="gpdel-t" class="display" data-part="dialog-title">{t('games.profile.delete.title', { game: displayName(target) })}</h2>
    <p id="gpdel-d" data-part="dialog-text">
      {t('games.profile.delete.text')}
    </p>
    <div class="actions" data-part="dialog-actions">
      <button class="btn danger" disabled={deleting} onclick={remove}>{t('library.action.delete')}</button>
      <button class="btn" data-cancel onclick={() => (confirming = false)}>{t('common.cancel')}</button>
    </div>
  </dialog>
{/if}

<style>
  @layer windows11 {
    .scroll {
      flex: 1;
      min-height: 0;
      overflow: auto;
      padding: 18px 32px 32px;
    }

    .body {
      max-width: 960px;
    }

    .lead,
    .muted {
      margin: 0 0 12px;
      color: var(--mut);
      font-size: 13px;
    }

    .none {
      margin-top: 40px;
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: 10px;
      color: var(--mut);
      text-align: center;
    }

    .none h2 {
      margin: 0;
      color: var(--tx);
      font-size: 20px;
      line-height: 28px;
    }

    .none p {
      margin: 0;
      max-width: 460px;
      font-size: 13.5px;
    }

    .err {
      display: flex;
      align-items: center;
      gap: 6px;
      min-height: 18px;
      color: var(--danger);
      font-size: 12.5px;
    }

    .msg {
      display: flex;
      align-items: flex-start;
      gap: 10px;
      padding: 10px 14px;
      background: var(--danger-bg);
      border: 1px solid var(--line);
      border-radius: 5px;
      font-size: 13.5px;
    }

    .msg > :global(.ic) {
      margin-top: 3px;
      color: var(--danger);
    }

    .grow {
      flex: 1;
      min-width: 0;
    }

    b {
      font-weight: 600;
    }

    .detail {
      color: var(--mut);
      font-size: 12.5px;
      word-break: break-word;
    }

    dialog {
      width: 440px;
      padding: 22px 24px 20px;
      border: 1px solid var(--line);
      border-radius: var(--radius-card);
      background: var(--dialog);
      color: var(--tx);
      box-shadow: var(--shadow-menu);
    }

    dialog::backdrop {
      background: var(--backdrop);
    }

    dialog h2 {
      margin: 0 0 8px;
      font-size: 20px;
      line-height: 28px;
    }

    dialog p {
      margin: 0;
      color: var(--mut);
      font-size: 13.5px;
    }

    .actions {
      display: flex;
      justify-content: flex-end;
      gap: 8px;
      margin-top: 20px;
    }
  }
</style>
