<script lang="ts" module>
  /// What the editor changes of a profile: its name (`''`: none) and keys.
  export type ProfileDraft = { name: string; overrides: ProfileOverrides }
</script>

<script lang="ts">
  import { tick } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import { stem } from '../lib/format'
  import { FIELDS, effective, formatValue, setInherited, setValue, type Field } from '../lib/profileForm'
  import { DEFAULT_MBPS, FPS_CHOICES, RESOLUTIONS, TRACKS, validateOverrides } from '../lib/settingsForm'
  import type { Codec, GameProfile, ProfileOverrides, Track } from '../lib/types'
  import Segmented from './Segmented.svelte'

  // The keys of one game profile: each one inherited (the value of the
  // default profile shown) or set for this game.
  let {
    uid,
    profile,
    base,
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

  let errors = $derived(validateOverrides(draft.overrides))
  let canSave = $derived(dirty && !busy && Object.keys(errors).length === 0)
  let own = $derived(FIELDS.filter(({ field }) => draft.overrides[field] !== undefined).length)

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
  const factors = [2, 3, 4].map((f) => ({ value: f, label: `×${f}` }))

  const id = (field: Field) => `${uid}-${field}`

  function set<F extends Field>(field: F, value: Required<ProfileOverrides>[F]) {
    draft.overrides = setValue(draft.overrides, field, value)
  }

  /// Set for this game, starting from the value it inherits; the focus goes
  /// to the control.
  async function customize(field: Field) {
    set(field, effective(field, base, draft.overrides).value)
    await tick()
    const control = document.getElementById(id(field))
    const target = control?.querySelector<HTMLElement>('input:checked, input, select') ?? control
    target?.focus()
  }

  /// Inherited again; the focus stays on the button of the line.
  async function inherit(field: Field) {
    draft.overrides = setInherited(draft.overrides, field)
    await tick()
    document.getElementById(`${id(field)}-b`)?.focus()
  }

  function resetAll() {
    // `upload_auto` (Plan 6, not shown) stays as it is.
    draft.overrides = FIELDS.reduce((o, { field }) => setInherited(o, field), draft.overrides)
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
<div class="ed" id="{uid}-panel" onkeydown={keydown}>
  <h3 class="visually-hidden" id="{uid}-h" tabindex="-1">Profil de {profile.name ?? stem(profile.exe)}</h3>

  <fieldset disabled={saving} aria-busy={saving}>
  <legend class="visually-hidden">Réglages du profil</legend>
  <div class="line name">
    <div class="text">
      <label class="title" for="{uid}-name">Nom affiché</label>
      <span class="desc" id="{uid}-name-d">Facultatif. Sans nom, le jeu prend celui de l'exécutable.</span>
    </div>
    <div class="control">
      <input
        id="{uid}-name"
        class="fld"
        placeholder={stem(profile.exe)}
        bind:value={draft.name}
        aria-describedby="{uid}-name-d"
      />
    </div>
  </div>

  {#each FIELDS as { field, label } (field)}
    {@const value = effective(field, base, draft.overrides)}
    {@const mine = value.from === 'jeu'}
    {@const fieldError = errors[field]}
    <div class="line" class:mine class:invalid={!!fieldError}>
      <div class="text">
        <label class="title" id="{id(field)}-t" for={mine ? id(field) : `${id(field)}-b`}>{label}</label>
        {#if mine}
          <span class="desc" id="{id(field)}-d">
            Pour ce jeu. Par défaut : {formatValue(field, effective(field, base, {}).value)}.
          </span>
        {:else}
          <span class="inh" id="{id(field)}-d">Hérité, {formatValue(field, value.value)}</span>
        {/if}
        <span class="error" id="{id(field)}-e" aria-live="polite">
          {#if fieldError}<Icon name="warn" size={13} />{fieldError}{/if}
        </span>
      </div>
      <div class="control">
        {#if mine}
          {#if field === 'auto_buffer' || field === 'mic' || field === 'voice' || field === 'hotsampling'}
            <span class="state" aria-hidden="true">{draft.overrides[field] ? 'Activé' : 'Désactivé'}</span>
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
            <select
              id={id(field)}
              class="fld"
              bind:value={() => draft.overrides.resolution, (v) => v && set('resolution', v)}
              aria-describedby="{id(field)}-d"
            >
              {#each RESOLUTIONS as option (option.value)}<option value={option.value}>{option.label}</option>{/each}
            </select>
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
              aria-label="Débit en Mbit/s"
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
              Auto
            </label>
          {:else if field === 'codec'}
            <Segmented id={id(field)} bind:value={() => draft.overrides.codec ?? 'hevc', (v) => set('codec', v)} options={codecs} />
          {:else if field === 'tracks'}
            <div class="tracks" role="group" id={id(field)} aria-labelledby="{id(field)}-t" aria-describedby="{id(field)}-d">
              {#each TRACKS as track (track.track)}
                <label class="trk">
                  <input
                    type="checkbox"
                    checked={effective('tracks', base, draft.overrides).value.includes(track.track)}
                    onchange={(e) => toggleTrack(track.track, e.currentTarget.checked)}
                  />
                  {track.title}
                </label>
              {/each}
            </div>
          {:else if field === 'hotsampling_factor'}
            <Segmented
              id={id(field)}
              bind:value={() => draft.overrides.hotsampling_factor ?? 2, (v) => set('hotsampling_factor', v)}
              options={factors}
            />
          {/if}
        {/if}
        <button
          class="btn ghost act"
          id="{id(field)}-b"
          aria-label="{mine ? 'Hériter du profil par défaut' : 'Personnaliser pour ce jeu'} : {label}"
          aria-describedby="{id(field)}-d"
          onclick={() => (mine ? inherit(field) : customize(field))}
        >
          {mine ? 'Hériter' : 'Personnaliser'}
        </button>
      </div>
    </div>
  {/each}
  </fieldset>

  {#if current}
    <p class="note" id="{uid}-note">
      <Icon name="info" size={14} />
      Ce jeu est en cours : le hotsampling change dès le prochain screenshot, la vidéo et l'audio au prochain démarrage
      du buffer, le buffer automatique au prochain lancement du jeu.
    </p>
  {/if}

  {#if error}
    <div class="failed" role="alert">
      <Icon name="warn" size={14} />
      <span>{error}<span class="detail">Vos modifications sont toujours là : corrigez-les, puis enregistrez de nouveau.</span></span>
    </div>
  {/if}

  {#if deleteError}
    <div class="failed" role="alert">
      <Icon name="warn" size={14} />
      <span>{deleteError}<span class="detail">Le profil et son fichier sont toujours là.</span></span>
    </div>
  {/if}

  <div class="actions">
    <button class="btn ghost danger-text" id="{uid}-del" onclick={ondelete} disabled={busy}><Icon name="trash" size={14} />Supprimer le profil</button>
    <button class="btn ghost" onclick={resetAll} disabled={saving || own === 0}>Tout rétablir</button>
    <span class="grow"></span>
    {#if Object.keys(errors).length}
      <span class="status danger">Corrigez les champs en rouge</span>
    {:else if dirty}
      <span class="status">Modifications non enregistrées</span>
    {:else if saved}
      <span class="status ok" role="status"><Icon name="check" size={13} />Profil enregistré</span>
    {/if}
    <button class="btn" onclick={ondiscard} disabled={!dirty || saving}>Annuler les modifications</button>
    <button class="btn pri" onclick={onsave} disabled={!canSave} aria-busy={saving} title="Enregistrer le profil (Ctrl+S)">
      {saving ? 'Enregistrement…' : 'Enregistrer le profil'}
    </button>
  </div>
</div>

<style>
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
    border: 1px solid var(--line);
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
</style>
