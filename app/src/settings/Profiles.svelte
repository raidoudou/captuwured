<script lang="ts">
  import { onMount, tick } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import { pickExe, profileAdd, profileDelete, profileSave, profilesList } from '../lib/api'
  import { chips, displayName, effective, findProfile, initials, sameOverrides, splitWarning } from '../lib/profileForm'
  import type { EngineStatus, GameProfile, ProfileOverrides, ProfilesView, ShareConfig } from '../lib/types'
  import ProfileEditor, { type ProfileDraft } from './ProfileEditor.svelte'

  // Jeux et profils (mockup B): the default profile, then one line per game
  // profile of `profiles\`; a line opens its editor. Each profile is saved
  // on its own (not with the settings of the page): the engine reads the
  // file again by itself.
  let {
    base,
    share,
    uploaders,
    status,
    ondefault,
  }: {
    /// `[profile]` of `config.toml` as saved: what the games inherit.
    base: ProfileOverrides
    /// `[share]` as saved: the destination inherited, the warnings accepted.
    share: ShareConfig | null
    /// The ShareX uploaders imported, by name.
    uploaders: string[]
    status: EngineStatus | null
    /// Go to the default profile (section Enregistrement).
    ondefault: () => void
  } = $props()

  let view = $state.raw<ProfilesView | null>(null)
  let loadError = $state<string | null>(null)

  /// The profile whose editor is open (`exe` in lower case).
  let open = $state<string | null>(null)
  /// The edits of each profile opened, kept when its editor closes.
  let drafts = $state<Record<string, ProfileDraft>>({})
  let saving = $state<string | null>(null)
  let saveErrors = $state<Record<string, string>>({})
  /// The profile saved last (its editor says so until it is edited).
  let justSaved = $state<string | null>(null)
  /// A profile went to the recycle bin.
  let done = $state<string | null>(null)

  let addName = $state('')
  let adding = $state(false)
  let addError = $state<string | null>(null)
  let pickButton = $state<HTMLButtonElement>()

  let confirming = $state<GameProfile | null>(null)
  let deleting = $state(false)
  /// Why the last delete failed, and of which profile (French title, then
  /// the reason).
  let deleteError = $state<{ key: string; message: string } | null>(null)
  /// A save or a delete is running: no other one starts meanwhile (their
  /// buttons wait), so that none is dropped without a word nor run twice.
  let busy = $derived(saving !== null || deleting)

  const key = (p: GameProfile) => p.exe.toLowerCase()
  /// Prefix of the ids of a profile: its place in the list. Not its name,
  /// which gives the same id to two games once reduced to ASCII.
  const uid = (p: GameProfile) => `p-${view?.profiles.findIndex((q) => key(q) === key(p)) ?? -1}`
  const fileName = (p: GameProfile) => p.file.split(/[\\/]/).pop() ?? p.file
  const fresh = (p: GameProfile): ProfileDraft => ({ name: p.name ?? '', overrides: structuredClone(p.overrides) })

  function isDirty(p: GameProfile): boolean {
    const draft = drafts[key(p)]
    return !!draft && (draft.name.trim() !== (p.name ?? '') || !sameOverrides($state.snapshot(draft.overrides), p.overrides))
  }

  let currentExe = $derived(status?.game_exe ?? null)
  let currentHasProfile = $derived(!!view && !!findProfile(view.profiles, currentExe))
  let warnings = $derived((view?.warnings ?? []).map(splitWarning))

  async function load() {
    try {
      view = await profilesList()
      loadError = null
    } catch (e) {
      loadError = String(e)
    }
  }

  onMount(() => {
    void load()
  })

  function toggle(p: GameProfile) {
    done = null
    deleteError = null
    if (open === key(p)) {
      open = null
      return
    }
    open = key(p)
    drafts[key(p)] ??= fresh(p)
  }

  function replace(saved: GameProfile) {
    if (!view) return
    view = { ...view, profiles: view.profiles.map((p) => (key(p) === key(saved) ? saved : p)) }
  }

  async function save(p: GameProfile) {
    const draft = drafts[key(p)]
    if (!draft || busy) return
    saving = key(p)
    justSaved = null
    done = null
    deleteError = null
    delete saveErrors[key(p)]
    try {
      const saved = await profileSave({
        ...p,
        name: draft.name.trim() || null,
        overrides: $state.snapshot(draft.overrides),
      })
      replace(saved)
      drafts[key(p)] = fresh(saved)
      justSaved = key(saved)
    } catch (e) {
      saveErrors[key(p)] = String(e)
    } finally {
      saving = null
    }
  }

  function discard(p: GameProfile) {
    drafts[key(p)] = fresh(p)
    delete saveErrors[key(p)]
  }

  /// A new profile from `exe` (a full path from the picker is fine); its
  /// editor opens.
  async function add(exe: string) {
    adding = true
    addError = null
    done = null
    try {
      const created = await profileAdd(exe, addName.trim() || null)
      addName = ''
      await load()
      open = key(created)
      drafts[key(created)] = fresh(created)
      await tick()
      document.getElementById(`${uid(created)}-h`)?.focus()
      document.getElementById(`${uid(created)}-row`)?.scrollIntoView({ block: 'nearest' })
    } catch (e) {
      addError = String(e)
    } finally {
      adding = false
    }
  }

  async function pick() {
    addError = null
    try {
      const exe = await pickExe("Exécutable du jeu")
      if (exe) await add(exe)
    } catch (e) {
      addError = String(e)
    }
  }

  async function remove(p: GameProfile) {
    if (!view || busy) return
    const index = view.profiles.findIndex((q) => key(q) === key(p))
    deleting = true
    done = null
    deleteError = null
    try {
      await profileDelete(p.exe)
      delete drafts[key(p)]
      delete saveErrors[key(p)]
      if (open === key(p)) open = null
      await load()
      done = `Profil de ${displayName(p)} mis à la corbeille.`
      await tick()
      // The focus goes to the next profile, else the previous, else « Choisir un .exe ».
      const list = view?.profiles ?? []
      const next = list[Math.min(index, list.length - 1)]
      ;(next ? document.getElementById(`${uid(next)}-row`) : pickButton)?.focus()
    } catch (e) {
      deleteError = { key: key(p), message: String(e) }
    } finally {
      deleting = false
    }
    if (deleteError) {
      // The dialog took the focus and is gone: back to where the delete
      // was asked (its button waits no more), next to the reason.
      await tick()
      ;(document.getElementById(`${uid(p)}-del`) ?? document.getElementById(`${uid(p)}-row`))?.focus()
    }
  }

  // The confirmation: a modal dialog, « Annuler » focused (Enter must not
  // send the file to the recycle bin by mistake).
  function modal(dialog: HTMLDialogElement) {
    dialog.showModal()
    dialog.querySelector<HTMLButtonElement>('[data-cancel]')?.focus()
  }

  async function closeConfirm(p: GameProfile | null) {
    confirming = null
    if (p) await remove(p)
    else {
      await tick()
      const opened = view && open ? view.profiles.find((q) => key(q) === open) : undefined
      if (opened) document.getElementById(`${uid(opened)}-del`)?.focus()
    }
  }
</script>

{#if loadError}
  <div class="msg danger" role="alert">
    <Icon name="warn" size={14} />
    <span class="grow"><b>Les profils ne sont pas disponibles.</b> <span class="detail">{loadError}</span></span>
    <button class="btn" onclick={load}>Réessayer</button>
  </div>
{/if}

{#if warnings.length}
  <div class="msg danger" role="alert">
    <Icon name="warn" size={14} />
    <span class="grow">
      <b>Problèmes dans les fichiers de profil.</b>
      Corrigez-les dans le dossier <span class="mono">profiles</span> ; les fichiers sont relus tout seuls.
      <ul>
        {#each warnings as warning, i (i)}
          <li>
            {#if warning.name}<span class="name" title={warning.file}>{warning.name}</span> : {/if}<span class="detail"
              >{warning.reason}</span
            >
          </li>
        {/each}
      </ul>
    </span>
  </div>
{/if}

{#if done}
  <div class="msg" role="status">
    <Icon name="check" size={14} />
    <span class="grow">{done}</span>
    <button class="btn ghost close" aria-label="Fermer" onclick={() => (done = null)}><Icon name="x" size={14} /></button>
  </div>
{/if}

<div class="gm default">
  <span class="ini" aria-hidden="true">DF</span>
  <span class="who">
    <span class="name">Profil par défaut</span>
    <span class="exe">Base de tous les jeux, dans Enregistrement</span>
  </span>
  <span class="chips"><span class="none">Hérité par chaque jeu</span></span>
  <span class="state">{effective('auto_buffer', base, {}).value ? 'Buffer auto' : 'Buffer manuel'}</span>
  <button class="btn ghost" onclick={ondefault}>Modifier</button>
</div>

{#if view}
  {#each view.profiles as profile (key(profile))}
    {@const isOpen = open === key(profile)}
    {@const current = !!currentExe && currentExe.toLowerCase() === key(profile)}
    {@const shown = drafts[key(profile)]?.overrides ?? profile.overrides}
    {@const summary = chips(shown)}
    <button
      class="gm"
      class:on={isOpen}
      id="{uid(profile)}-row"
      aria-expanded={isOpen}
      aria-controls={isOpen ? `${uid(profile)}-panel` : undefined}
      onclick={() => toggle(profile)}
    >
      <span class="ini" aria-hidden="true">{initials(profile)}</span>
      <span class="who">
        <span class="name"
          >{displayName(profile)}{#if current}<span class="cur">En cours</span>{/if}{#if isDirty(profile)}<span class="mod"
              >Non enregistré</span
            >{/if}</span
        >
        <span class="exe">{profile.exe} · {fileName(profile)}</span>
      </span>
      <span class="chips">
        {#each summary as text (text)}<span class="chip">{text}</span>{:else}<span class="none">Aucune modification</span>{/each}
      </span>
      <span class="state">{effective('auto_buffer', base, shown).value ? 'Buffer auto' : 'Buffer manuel'}</span>
      <Icon name={isOpen ? 'chev' : 'chevr'} size={14} />
    </button>
    {#if isOpen && drafts[key(profile)]}
      <ProfileEditor
        uid={uid(profile)}
        {profile}
        {base}
        {share}
        {uploaders}
        bind:draft={drafts[key(profile)]}
        dirty={isDirty(profile)}
        {current}
        saving={saving === key(profile)}
        {busy}
        saved={justSaved === key(profile) && !isDirty(profile)}
        error={saveErrors[key(profile)] ?? null}
        deleteError={deleteError?.key === key(profile) ? deleteError.message : null}
        onsave={() => save(profile)}
        ondiscard={() => discard(profile)}
        ondelete={() => (confirming = profile)}
      />
    {/if}
  {:else}
    <p class="empty">Aucun profil de jeu : chaque jeu prend le profil par défaut.</p>
  {/each}
{/if}

<div class="add" role="group" aria-labelledby="add-t" aria-describedby="add-d">
  <div class="add-head">
    <span class="title" id="add-t">Ajouter un jeu</span>
    <span class="desc" id="add-d">Le profil commence vide : le jeu hérite de tout, puis vous changez ce qui doit l'être.</span>
  </div>
  <div class="add-row">
    <label class="visually-hidden" for="add-name">Nom du jeu (facultatif)</label>
    <input
      id="add-name"
      class="fld"
      placeholder="Nom (facultatif)"
      bind:value={addName}
      disabled={adding}
      aria-describedby="add-d add-e"
    />
    {#if currentExe}
      <button
        class="btn pri"
        disabled={adding || currentHasProfile}
        aria-describedby={currentHasProfile ? 'add-cur' : undefined}
        onclick={() => currentExe && add(currentExe)}
      >
        <Icon name="plus" size={14} />Jeu en cours ({currentExe})
      </button>
    {/if}
    <button class="btn" class:pri={!currentExe} bind:this={pickButton} disabled={adding} aria-busy={adding} onclick={pick}>
      <Icon name="folder" size={14} />{adding ? 'Ajout…' : 'Choisir un .exe…'}
    </button>
  </div>
  {#if currentExe && currentHasProfile}
    <p class="hint" id="add-cur">Le jeu en cours, {currentExe}, a déjà un profil.</p>
  {/if}
  <p class="err" id="add-e" aria-live="polite">{#if addError}<Icon name="warn" size={13} />{addError}{/if}</p>
</div>

{#if confirming}
  {@const target = confirming}
  <dialog
    use:modal
    oncancel={(e) => {
      // Escape: the dialog goes with `confirming` (not left closed in the page).
      e.preventDefault()
      void closeConfirm(null)
    }}
    onclose={() => confirming === target && closeConfirm(null)} aria-labelledby="pdel-t" aria-describedby="pdel-d">
    <h2 id="pdel-t" class="display">Supprimer le profil de {displayName(target)} ?</h2>
    <p id="pdel-d">
      Le fichier {fileName(target)} va dans la corbeille de Windows ; vous pourrez l'y restaurer. Le jeu reprend le profil
      par défaut.
    </p>
    <div class="actions">
      <button class="btn danger" disabled={busy} onclick={() => closeConfirm(target)}>Mettre à la corbeille</button>
      <button class="btn" data-cancel onclick={() => closeConfirm(null)}>Annuler</button>
    </div>
  </dialog>
{/if}

<style>
  .gm {
    display: grid;
    grid-template-columns: 36px minmax(180px, 260px) 1fr auto 30px;
    align-items: center;
    gap: 14px;
    width: 100%;
    min-height: 62px;
    padding: 8px 18px;
    background: var(--card);
    border: 1px solid var(--card-line);
    border-radius: 6px;
    margin-bottom: 3px;
    text-align: left;
    box-shadow: var(--shadow);
  }

  button.gm:hover,
  button.gm:focus-visible {
    background: var(--sub);
  }

  .gm.on {
    border-radius: 6px 6px 0 0;
    margin-bottom: 0;
  }

  .gm.default {
    grid-template-columns: 36px minmax(180px, 260px) 1fr auto auto;
  }

  .ini {
    width: 36px;
    height: 36px;
    border-radius: 6px;
    display: grid;
    place-items: center;
    font-size: 12px;
    font-weight: 700;
    background: var(--acc-bg);
    color: var(--acc);
  }

  .default .ini {
    background: var(--sub);
    color: var(--mut);
    border: 1px solid var(--line);
  }

  .who {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .name {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
    font-size: 14px;
  }

  .exe {
    color: var(--mut);
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    min-width: 0;
  }

  .chip,
  .cur,
  .mod {
    display: inline-flex;
    align-items: center;
    height: 22px;
    padding: 0 9px;
    border-radius: 11px;
    font-size: 12px;
    font-weight: 400;
    white-space: nowrap;
  }

  .chip {
    background: var(--acc-bg);
    color: var(--tx);
  }

  .cur {
    background: var(--ok-bg);
    color: var(--ok);
  }

  .mod {
    background: var(--sub);
    color: var(--mut);
    border: 1px solid var(--line);
  }

  .none,
  .state {
    color: var(--mut);
    font-size: 12px;
    white-space: nowrap;
  }

  .empty {
    margin: 8px 0;
    color: var(--mut);
    font-size: 13px;
  }

  .add {
    margin-top: 12px;
    padding: 12px 18px 10px;
    background: var(--card);
    border: 1px solid var(--card-line);
    border-radius: 6px;
  }

  .add-head {
    display: flex;
    flex-direction: column;
    margin-bottom: 8px;
  }

  .title {
    font-size: 14px;
  }

  .desc,
  .hint {
    color: var(--mut);
    font-size: 12px;
  }

  .add-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .add-row .fld {
    width: 220px;
  }

  .hint {
    margin: 6px 0 0;
  }

  .err {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 18px;
    margin: 4px 0 0;
    color: var(--danger);
    font-size: 12.5px;
  }

  .msg {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    margin-bottom: 8px;
    padding: 10px 14px;
    background: var(--sub);
    border: 1px solid var(--line);
    border-radius: 5px;
    font-size: 13.5px;
  }

  .msg > :global(.ic) {
    margin-top: 3px;
    color: var(--mut);
  }

  .msg.danger {
    background: var(--danger-bg);
  }

  .msg.danger > :global(.ic) {
    color: var(--danger);
  }

  .grow {
    flex: 1;
    min-width: 0;
  }

  b {
    font-weight: 600;
  }

  ul {
    margin: 6px 0 0;
    padding-left: 18px;
  }

  li .name {
    display: inline;
  }

  .detail {
    color: var(--mut);
    font-size: 12.5px;
    word-break: break-word;
  }

  .mono {
    font-family: Consolas, "Cascadia Mono", monospace;
    font-size: 12.5px;
  }

  .close {
    height: 24px;
    padding: 0 6px;
    color: var(--mut);
  }

  dialog {
    width: 440px;
    padding: 22px 24px 20px;
    border: 1px solid var(--line);
    border-radius: 8px;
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
</style>
