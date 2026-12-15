<script lang="ts">
  import { onMount } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import { openPage, profilesList } from '../lib/api'
  import { effective, splitWarning } from '../lib/profileForm'
  import type { ProfileOverrides, ProfilesView } from '../lib/types'

  // Jeux et profils: the default profile, the problems of the files of
  // `profiles\`, and the way to Jeux, where each game has its profile (on
  // its page, tab Profil).
  let {
    base,
    ondefault,
  }: {
    /// `[profile]` of `config.toml` as saved: what the games inherit.
    base: ProfileOverrides
    /// Go to the default profile (section Enregistrement).
    ondefault: () => void
  } = $props()

  let view = $state.raw<ProfilesView | null>(null)
  let loadError = $state<string | null>(null)
  let navError = $state<string | null>(null)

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

  function openGames() {
    navError = null
    openPage('games').catch((e) => (navError = String(e)))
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

<div class="gm">
  <span class="ini" aria-hidden="true">DF</span>
  <span class="who">
    <span class="name">Profil par défaut</span>
    <span class="exe">Base de tous les jeux, dans Enregistrement</span>
  </span>
  <span class="none">Hérité par chaque jeu</span>
  <span class="state">{effective('auto_buffer', base, {}).value ? 'Buffer auto' : 'Buffer manuel'}</span>
  <button class="btn ghost" onclick={ondefault}>Modifier</button>
</div>

<div class="games">
  <span class="who">
    <span class="title">Les réglages de chaque jeu se font dans Jeux.</span>
    <span class="desc"
      >Un profil se crée tout seul quand un jeu est détecté ; sa page, onglet Profil, change ce qui doit l'être.</span
    >
  </span>
  <button class="btn" onclick={openGames}><Icon name="game" size={14} />Ouvrir Jeux</button>
</div>
{#if navError}<p class="err" role="alert"><Icon name="warn" size={13} />{navError}</p>{/if}

<style>
  .gm,
  .games {
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: 62px;
    padding: 8px 18px;
    background: var(--card);
    border: 1px solid var(--card-line);
    border-radius: 6px;
    box-shadow: var(--shadow);
  }

  .games {
    margin-top: 12px;
  }

  .ini {
    flex: none;
    width: 36px;
    height: 36px;
    border-radius: 6px;
    display: grid;
    place-items: center;
    font-size: 12px;
    font-weight: 700;
    background: var(--sub);
    color: var(--mut);
    border: 1px solid var(--line);
  }

  .who {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .name {
    font-weight: 600;
    font-size: 14px;
  }

  .title {
    font-size: 14px;
  }

  .exe,
  .desc {
    color: var(--mut);
    font-size: 12px;
  }

  .none,
  .state {
    color: var(--mut);
    font-size: 12px;
    white-space: nowrap;
  }

  .err {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 6px 0 0;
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
</style>
