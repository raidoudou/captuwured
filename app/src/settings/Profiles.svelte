<script lang="ts">
  import { onMount } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import { openPage, profilesList } from '../lib/api'
  import { t } from '../lib/i18n.svelte'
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
  /// The text around the name of the folder, shown apart.
  let problems = $derived.by(() => {
    const [before, after = ''] = t('settings.profiles.problems.text', { folder: '\u0000' }).split('\u0000')
    return [before, after]
  })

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
  <div class="msg danger" role="alert" data-part="settings-message">
    <Icon name="warn" size={14} />
    <span class="grow"><b>{t('settings.profiles.unavailable')}</b> <span class="detail">{loadError}</span></span>
    <button class="btn" onclick={load}>{t('common.retry')}</button>
  </div>
{/if}

{#if warnings.length}
  <div class="msg danger" role="alert" data-part="settings-message">
    <Icon name="warn" size={14} />
    <span class="grow">
      <b>{t('settings.profiles.problems.title')}</b>
      {problems[0]}<span class="mono">profiles</span>{problems[1]}
      <ul>
        {#each warnings as warning, i (i)}
          <li>
            {#if warning.name}<span class="name" title={warning.file}>{warning.name}</span>{t('common.colon')}{/if}<span
              class="detail">{warning.reason}</span
            >
          </li>
        {/each}
      </ul>
    </span>
  </div>
{/if}

<div class="gm" data-part="default-profile">
  <span class="ini" aria-hidden="true" data-part="default-profile-badge">{t('settings.profiles.default.initials')}</span>
  <span class="who">
    <span class="name">{t('settings.profiles.default.name')}</span>
    <span class="exe">{t('settings.profiles.default.where')}</span>
  </span>
  <span class="none">{t('settings.profiles.default.inherited')}</span>
  <span class="state"
    >{effective('auto_buffer', base, {}).value
      ? t('settings.profiles.default.auto')
      : t('settings.profiles.default.manual')}</span
  >
  <button class="btn ghost" onclick={ondefault}>{t('settings.profiles.default.edit')}</button>
</div>

<div class="games" data-part="games-link">
  <span class="who">
    <span class="title">{t('settings.profiles.games.title')}</span>
    <span class="desc">{t('settings.profiles.games.text')}</span>
  </span>
  <button class="btn" onclick={openGames}><Icon name="game" size={14} />{t('settings.profiles.games.open')}</button>
</div>
{#if navError}<p class="err" role="alert"><Icon name="warn" size={13} />{navError}</p>{/if}

<style>
  @layer windows11 {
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
  }
</style>
