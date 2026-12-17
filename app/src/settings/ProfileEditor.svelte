<script lang="ts" module>
  /// What the editor changes of a profile: its name (`''`: none) and keys.
  export type ProfileDraft = { name: string; overrides: ProfileOverrides }
</script>

<script lang="ts">
  import { tick } from 'svelte'

  import ConfirmPublic from '../library/ConfirmPublic.svelte'
  import Icon from '../lib/Icon.svelte'
  import Select from '../lib/Select.svelte'
  import { shareAcceptPublic } from '../lib/api'
  import { stem } from '../lib/format'
  import { t } from '../lib/i18n.svelte'
  import {
    FIELDS,
    SHARE_ROWS,
    UPLOAD_WHEN,
    autoPublicWarning,
    customizeAll,
    displayName,
    effective,
    formatValue,
    setInherited,
    setValue,
    trackLabel,
    withShareDefault,
    type Field,
  } from '../lib/profileForm'
  import { DEFAULT_MBPS, FPS_CHOICES, RESOLUTIONS, TRACKS, validateOverrides } from '../lib/settingsForm'
  import { destinationOptions } from '../lib/shareForm'
  import type { Codec, GameProfile, ProfileOverrides, ShareConfig, Track } from '../lib/types'
  import Segmented from './Segmented.svelte'

  // The keys of one game profile: each one inherited (the value of the
  // default profile shown) or set for this game.
  let {
    uid,
    profile,
    base: profileBase,
    share,
    uploaders,
    draft = $bindable(),
    dirty,
    current,
    saving,
    busy,
    saved,
    error,
    deleteError,
    onsave,
    ondiscard,
    ondelete,
  }: {
    /// Prefix of the ids of the editor.
    uid: string
    /// The profile as saved.
    profile: GameProfile
    /// `[profile]` of `config.toml`, inherited.
    base: ProfileOverrides
    /// `[share]` as saved: the destination inherited when `[profile]` sets
    /// none, and the « fichier public » warnings accepted.
    share: ShareConfig | null
    /// The ShareX uploaders imported, by name.
    uploaders: string[]
    draft: ProfileDraft
    dirty: boolean
    /// The game the engine follows now.
    current: boolean
    /// This profile is being saved.
    saving: boolean
    /// A profile (this one or another) is being saved or deleted: saving
    /// and deleting wait.
    busy: boolean
    /// Saved just now (and not edited since).
    saved: boolean
    /// Why the last save failed (French title, engine detail).
    error: string | null
    /// Why the profile could not be deleted (French title, then the reason).
    deleteError: string | null
    onsave: () => void
    ondiscard: () => void
    ondelete: () => void
  } = $props()

  /// What the game inherits: `[profile]`, with the destination of `[share]`
  /// when `[profile]` sets none.
  let base = $derived(withShareDefault(profileBase, share?.default_destination ?? 'fireshare'))
  let publicOk = $derived(share?.public_ok ?? [])

  /// The recording keys, then the « Partage » group.
  const ROWS: readonly { field: Field; label: string; description?: string }[] = [...FIELDS, ...SHARE_ROWS]

  let errors = $derived(validateOverrides(draft.overrides))
  let canSave = $derived(dirty && !busy && Object.keys(errors).length === 0)
  let own = $derived(ROWS.filter(({ field }) => draft.overrides[field] !== undefined).length)

  let visibility = $derived([
    { value: 'private' as const, label: t('profile.value.private') },
    { value: 'public' as const, label: t('profile.value.public') },
  ])

  // The « fichier public » dialog: before the game sends to a ShareX host on
  // its own.
  let asking = $state<{ name: string; note: string; resolve: (ok: boolean) => void } | null>(null)
  let publicError = $state<string | null>(null)

  /// `next` replaces the keys of the game, once the warning of the ShareX
  /// host it would send to on its own is accepted (when it is a new one).
  /// `false`: declined or refused, nothing changed.
  async function apply(next: ProfileOverrides): Promise<boolean> {
    const before = autoPublicWarning(base, draft.overrides, publicOk)
    const name = autoPublicWarning(base, next, publicOk)
    if (name && name !== before) {
      const clips = effective('upload_auto', base, next).value
      const shots = effective('upload_screenshots', base, next).value
      const game = displayName({ ...profile, name: draft.name.trim() || profile.name })
      const note =
        clips && shots
          ? t('profile.public.note.both', { game })
          : clips
            ? t('profile.public.note.clips', { game })
            : t('profile.public.note.shots', { game })
      const ok = await new Promise<boolean>((resolve) => (asking = { name, note, resolve }))
      if (!ok) return false
      publicError = null
      try {
        await shareAcceptPublic(name)
      } catch (e) {
        publicError = String(e)
        return false
      }
    }
    draft.overrides = next
    return true
  }

  /// A share key changed by its control; the control shows the value kept
  /// until then (and again when the warning is declined).
  async function change<F extends Field>(field: F, value: Required<ProfileOverrides>[F]) {
    await apply(setValue(draft.overrides, field, value))
  }

  /// The bitrate shown when « Auto » is turned off.
  let mbps = $state(DEFAULT_MBPS)
  $effect.pre(() => {
    const value = effective('bitrate_mbps', base, draft.overrides).value
    if (typeof value === 'number') mbps = value
  })

  let fpsOptions = $derived(
    [...new Set([...FPS_CHOICES, effective('fps', base, profile.overrides).value, effective('fps', base, {}).value])]
      .sort((a, b) => a - b)
      .map((fps) => ({ value: fps, label: String(fps) })),
  )
  /// AV1 is never offered; shown only when a profile has it already.
  let codecs = $derived<{ value: Codec; label: string }[]>([
    { value: 'hevc', label: 'HEVC' },
    { value: 'h264', label: 'H.264' },
    ...(profile.overrides.codec === 'av1' || effective('codec', base, {}).value === 'av1'
      ? [{ value: 'av1' as const, label: 'AV1' }]
      : []),
  ])

  const id = (field: Field) => `${uid}-${field}`

  function set<F extends Field>(field: F, value: Required<ProfileOverrides>[F]) {
    draft.overrides = setValue(draft.overrides, field, value)
  }

  /// Set for this game, starting from the value it inherits; the focus goes
  /// to the control.
  async function customize(field: Field) {
    if (!(await apply(setValue(draft.overrides, field, effective(field, base, draft.overrides).value)))) return
    await tick()
    const control = document.getElementById(id(field))
    const target = control?.querySelector<HTMLElement>('input:checked, input, select') ?? control
    target?.focus()
  }

  /// Inherited again; the focus stays on the button of the line.
  async function inherit(field: Field) {
    await apply(setInherited(draft.overrides, field))
    await tick()
    document.getElementById(`${id(field)}-b`)?.focus()
  }

  function resetAll() {
    void apply(ROWS.reduce((o, { field }) => setInherited(o, field), draft.overrides))
  }

  /// Every line set for this game, from the value it inherits: the game no
  /// longer follows the default profile (until « Tout rétablir »).
  function customizeEvery() {
    void apply(customizeAll(base, draft.overrides, ROWS.map(({ field }) => field)))
  }

  function toggleTrack(track: Track, on: boolean) {
    const now = effective('tracks', base, draft.overrides).value
    const next = TRACKS.map((t) => t.track).filter((t) => (t === track ? on : now.includes(t)))
    set('tracks', next)
  }

  function keydown(event: KeyboardEvent) {
    // Ctrl+S saves this profile (not the settings of the page).
    if ((event.key === 's' || event.key === 'S') && event.ctrlKey && !event.altKey) {
      event.preventDefault()
      event.stopPropagation()
      if (canSave) onsave()
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="ed" id="{uid}-panel" onkeydown={keydown} data-part="profile-editor">
  <h3 class="visually-hidden" id="{uid}-h" tabindex="-1">{t('profile.heading', { game: profile.name ?? stem(profile.exe) })}</h3>

  <fieldset disabled={saving} aria-busy={saving}>
  <legend class="visually-hidden">{t('profile.legend')}</legend>
  <div class="line name" data-part="profile-row">
    <div class="text" data-part="profile-row-text">
      <label class="title" for="{uid}-name">{t('profile.name.title')}</label>
      <span class="desc" id="{uid}-name-d">{t('profile.name.description')}</span>
    </div>
    <div class="control" data-part="profile-row-control">
      <input
        id="{uid}-name"
        class="fld"
        placeholder={stem(profile.exe)}
        bind:value={draft.name}
        aria-describedby="{uid}-name-d"
      />
    </div>
  </div>

  {#each ROWS as { field, label, description } (field)}
    {@const value = effective(field, base, draft.overrides)}
    {@const mine = value.from === 'game'}
    {@const fieldError = errors[field]}
    {@const described = description ? `${id(field)}-x ${id(field)}-d` : `${id(field)}-d`}
    {#if field === SHARE_ROWS[0].field}<h4 class="grp" data-part="profile-group-title">{t('profile.group.share')}</h4>{/if}
    <div class="line" class:mine class:invalid={!!fieldError} data-part="profile-row">
      <div class="text" data-part="profile-row-text">
        <label class="title" id="{id(field)}-t" for={mine ? id(field) : `${id(field)}-b`}>{label}</label>
        {#if description}<span class="desc" id="{id(field)}-x">{description}</span>{/if}
        {#if mine}
          <span class="desc" id="{id(field)}-d">
            {t('profile.row.own', { value: formatValue(field, effective(field, base, {}).value) })}
          </span>
        {:else}
          <span class="inh" id="{id(field)}-d" data-part="profile-row-inherited">{t('profile.row.inherited', { value: formatValue(field, value.value) })}</span>
        {/if}
        <span class="error" id="{id(field)}-e" aria-live="polite" data-part="profile-row-error">
          {#if fieldError}<Icon name="warn" size={13} />{fieldError}{/if}
        </span>
      </div>
      <div class="control" data-part="profile-row-control">
        {#if mine}
          {#if field === 'auto_buffer' || field === 'mic' || field === 'voice'}
            <span class="state" aria-hidden="true">{draft.overrides[field] ? t('common.on') : t('common.off')}</span>
            <input
              type="checkbox"
              role="switch"
              class="tg"
              id={id(field)}
              bind:checked={() => draft.overrides[field] === true, (on) => set(field, on)}
              aria-describedby="{id(field)}-d"
            />
          {:else if field === 'buffer_seconds'}
            <input
              id={id(field)}
              class="fld num"
              type="number"
              min="1"
              max="3600"
              step="1"
              bind:value={() => draft.overrides.buffer_seconds, (v) => set('buffer_seconds', v as number)}
              aria-invalid={!!fieldError}
              aria-describedby="{id(field)}-d {id(field)}-e"
            />
            <span class="unit">s</span>
          {:else if field === 'resolution'}
            <Select
              id={id(field)}
              value={draft.overrides.resolution}
              options={RESOLUTIONS}
              onchange={(v) => v && set('resolution', v)}
              describedby="{id(field)}-d"
            />
          {:else if field === 'fps'}
            <Segmented
              id={id(field)}
              bind:value={() => draft.overrides.fps ?? 0, (v) => set('fps', v)}
              options={fpsOptions}
            />
          {:else if field === 'bitrate_mbps'}
            <input
              id="{id(field)}-mbps"
              class="fld num"
              type="number"
              min="1"
              max="1000"
              step="1"
              aria-label={t('profile.bitrate_label')}
              disabled={draft.overrides.bitrate_mbps === 'auto'}
              bind:value={() => mbps, (v) => ((mbps = v), set('bitrate_mbps', v))}
              aria-invalid={!!fieldError}
              aria-describedby="{id(field)}-d {id(field)}-e"
            />
            <span class="unit">Mbit/s</span>
            <label class="auto">
              <input
                type="checkbox"
                role="switch"
                class="tg"
                id={id(field)}
                bind:checked={() => draft.overrides.bitrate_mbps === 'auto', (on) => set('bitrate_mbps', on ? 'auto' : mbps)}
                aria-describedby="{id(field)}-d"
              />
              {t('profile.value.auto')}
            </label>
          {:else if field === 'codec'}
            <Segmented id={id(field)} bind:value={() => draft.overrides.codec ?? 'hevc', (v) => set('codec', v)} options={codecs} />
          {:else if field === 'tracks'}
            <div class="tracks" role="group" id={id(field)} aria-labelledby="{id(field)}-t" aria-describedby="{id(field)}-d" data-part="profile-tracks">
              {#each TRACKS as track (track.track)}
                <label class="trk">
                  <input
                    type="checkbox"
                    checked={effective('tracks', base, draft.overrides).value.includes(track.track)}
                    onchange={(e) => toggleTrack(track.track, e.currentTarget.checked)}
                  />
                  {trackLabel(track.track)}
                </label>
              {/each}
            </div>
          {:else if field === 'upload_auto' || field === 'upload_screenshots' || field === 'share_strip_voice'}
            <span class="state" aria-hidden="true">{draft.overrides[field] ? t('common.on') : t('common.off')}</span>
            <input
              type="checkbox"
              role="switch"
              class="tg"
              id={id(field)}
              checked={draft.overrides[field] === true}
              onchange={(e) => {
                const on = e.currentTarget.checked
                // Shown as it is until the change is kept.
                e.currentTarget.checked = !on
                void change(field, on)
              }}
              aria-describedby={described}
            />
          {:else if field === 'share_destination'}
            {@const current = draft.overrides.share_destination ?? ''}
            <Select
              id={id(field)}
              class="dest"
              value={current}
              options={destinationOptions(uploaders, current)}
              onchange={(next) => void change('share_destination', next)}
              describedby={described}
            />
          {:else if field === 'upload_when'}
            <Segmented
              id={id(field)}
              bind:value={() => draft.overrides.upload_when ?? 'limited', (v) => set('upload_when', v)}
              options={UPLOAD_WHEN}
              describedby="{described} {id(field)}-e"
            />
          {:else if field === 'fireshare_public'}
            <Segmented
              id={id(field)}
              bind:value={() => (draft.overrides.fireshare_public ? 'public' : 'private'),
              (v) => set('fireshare_public', v === 'public')}
              options={visibility}
            />
          {/if}
        {/if}
        <button
          class="btn ghost act"
          data-part="profile-row-toggle"
          id="{id(field)}-b"
          aria-label={mine ? t('profile.row.inherit_label', { label }) : t('profile.row.customize_label', { label })}
          aria-describedby={described}
          onclick={() => (mine ? inherit(field) : customize(field))}
        >
          {mine ? t('profile.row.inherit') : t('profile.row.customize')}
        </button>
      </div>
    </div>
  {/each}
  </fieldset>

  {#if current}
    <p class="note" id="{uid}-note" data-part="profile-note">
      <Icon name="info" size={14} />
      {t('profile.current_note')}
    </p>
  {/if}

  {#if error}
    <div class="failed" role="alert" data-part="profile-error">
      <Icon name="warn" size={14} />
      <span>{error}<span class="detail">{t('profile.error.save_detail')}</span></span>
    </div>
  {/if}

  {#if publicError}
    <div class="failed" role="alert" data-part="profile-error">
      <Icon name="warn" size={14} />
      <span>{publicError}<span class="detail">{t('profile.error.public_detail')}</span></span>
    </div>
  {/if}

  {#if deleteError}
    <div class="failed" role="alert" data-part="profile-error">
      <Icon name="warn" size={14} />
      <span>{deleteError}<span class="detail">{t('profile.error.delete_detail')}</span></span>
    </div>
  {/if}

  <div class="actions" data-part="profile-actions">
    <button class="btn ghost danger-text" id="{uid}-del" onclick={ondelete} disabled={busy}><Icon name="trash" size={14} />{t('profile.delete')}</button>
    <button class="btn ghost" onclick={resetAll} disabled={saving || own === 0}>{t('profile.reset_all')}</button>
    <button class="btn ghost" onclick={customizeEvery} disabled={saving || own === ROWS.length}>{t('profile.customize_all')}</button>
    <span class="grow"></span>
    {#if Object.keys(errors).length}
      <span class="status danger" data-part="profile-status">{t('profile.status.invalid')}</span>
    {:else if dirty}
      <span class="status" data-part="profile-status">{t('profile.status.dirty')}</span>
    {:else if saved}
      <span class="status ok" role="status" data-part="profile-status"><Icon name="check" size={13} />{t('profile.status.saved')}</span>
    {/if}
    <button class="btn" onclick={ondiscard} disabled={!dirty || saving}>{t('profile.discard')}</button>
    <button class="btn pri" onclick={onsave} disabled={!canSave} aria-busy={saving} title={t('common.with_shortcut', { label: t('profile.save'), shortcut: 'Ctrl+S' })}>
      {saving ? t('profile.saving') : t('profile.save')}
    </button>
  </div>

  {#if asking}
    {@const ask = asking}
    <ConfirmPublic
      name={ask.name}
      title={t('profile.public.title', { name: ask.name })}
      confirmLabel={t('profile.public.confirm', { name: ask.name })}
      note={ask.note}
      onconfirm={() => ask.resolve(true)}
      onclose={() => {
        ask.resolve(false)
        asking = null
      }}
    />
  {/if}
</div>

<style>
  @layer windows11 {
    .ed {
      padding: 4px 18px 14px 68px;
      background: var(--sub);
      border: 1px solid var(--line);
      border-top: 0;
      border-radius: 0 0 6px 6px;
      margin-bottom: 3px;
    }

    .line {
      display: grid;
      grid-template-columns: 1fr auto;
      gap: 2px 20px;
      align-items: center;
      min-height: 52px;
      padding: 6px 0;
      border-bottom: 1px solid var(--line);
    }

    .line.invalid .title {
      color: var(--danger);
    }

    .text {
      display: flex;
      flex-direction: column;
      min-width: 0;
    }

    .title {
      font-size: 13.5px;
    }

    .mine .title {
      font-weight: 600;
    }

    .desc,
    .inh {
      font-size: 12px;
    }

    .desc {
      color: var(--mut);
    }

    .inh {
      color: var(--dim);
    }

    .error {
      display: flex;
      align-items: center;
      gap: 6px;
      color: var(--danger);
      font-size: 12.5px;
    }

    .error:empty {
      display: none;
    }

    .control {
      display: flex;
      align-items: center;
      justify-content: flex-end;
      gap: 10px;
    }

    .name .fld {
      width: 240px;
    }

    :global(.sel.dest) {
      width: 220px;
    }

    .grp {
      margin: 16px 0 2px;
      font-size: 13.5px;
      font-weight: 600;
    }

    .num {
      width: 88px;
      text-align: right;
    }

    .unit,
    .state {
      color: var(--mut);
      font-size: 13px;
    }

    .state {
      min-width: 64px;
      text-align: right;
      color: var(--tx);
    }

    .auto {
      display: flex;
      align-items: center;
      gap: 8px;
      margin-left: 4px;
      font-size: 13.5px;
    }

    .tracks {
      display: flex;
      flex-wrap: wrap;
      justify-content: flex-end;
      gap: 4px 14px;
      max-width: 420px;
    }

    .trk {
      display: flex;
      align-items: center;
      gap: 6px;
      font-size: 13px;
    }

    .trk input {
      width: 16px;
      height: 16px;
      margin: 0;
      accent-color: var(--acc);
    }

    .act {
      min-width: 108px;
      justify-content: center;
    }

    .note,
    .failed {
      display: flex;
      align-items: flex-start;
      gap: 8px;
      margin: 10px 0 0;
      padding: 8px 12px;
      border-radius: 5px;
      font-size: 12.5px;
    }

    .note {
      color: var(--mut);
      background: var(--card);
      border: 1px solid var(--card-line);
    }

    .note :global(.ic),
    .failed :global(.ic) {
      margin-top: 1px;
    }

    .failed {
      background: var(--danger-bg);
      font-size: 13px;
    }

    .failed :global(.ic) {
      color: var(--danger);
    }

    .detail {
      display: block;
      color: var(--mut);
      font-size: 12px;
    }

    .actions {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 8px;
      margin-top: 12px;
    }

    .grow {
      flex: 1;
    }

    .status {
      color: var(--mut);
      font-size: 12.5px;
    }

    .status.ok {
      display: inline-flex;
      align-items: center;
      gap: 6px;
      color: var(--ok);
    }

    fieldset {
      margin: 0;
      padding: 0;
      border: 0;
      min-width: 0;
    }

    .status.danger,
    .danger-text {
      color: var(--danger);
    }
  }
</style>
