<script lang="ts">
  import { onMount } from 'svelte'

  import { gameLabel } from '../games/tiles'
  import { onConfigChanged, sessionRecapSet, settingsGet } from '../lib/api'
  import { t } from '../lib/i18n.svelte'
  import Icon from '../lib/Icon.svelte'
  import type { Config, SessionDetail, SessionLook } from '../lib/types'
  import { countsText, dayText, playedText, sameEvening, timesText } from './sessions'
  import SessionTimeline from './SessionTimeline.svelte'
  import ShareDialog from './ShareDialog.svelte'

  // The head of the page of a session, over the library locked on its
  // media: « Sessions » to go back, its day, what it holds, its timeline.
  let {
    session,
    onback,
    onpoint,
  }: {
    session: SessionDetail
    onback: () => void
    /// A point of the timeline: its media is to be shown in the list.
    onpoint: (id: number) => void
  } = $props()

  /// « Share the evening » is open.
  let sharing = $state(false)
  let shareButton = $state<HTMLButtonElement>()
  /// Another evening is opened (from a notification) while it is: what was
  /// chosen there, the voices first, is not for this one.
  let before = (() => session)()
  $effect(() => {
    if (!sameEvening(before, session)) sharing = false
    before = session
  })

  /// The look of the sessions, and whether their video has sound.
  type Told = Pick<Config['sessions'], 'look' | 'recap_sound'>
  const DEFAULTS: Told = { look: 'film', recap_sound: true }
  /// `null` until they are read: the timeline plays once, in its look.
  let told = $state<Told | null>(null)
  let error = $state<string | null>(null)

  async function setLook(look: SessionLook) {
    const { recap_sound } = told ?? DEFAULTS
    told = { look, recap_sound }
    error = null
    try {
      await sessionRecapSet(look, recap_sound)
    } catch (e) {
      // Shown all the same, but not kept.
      error = String(e)
    }
  }
  onMount(() => {
    const changed = onConfigChanged((config) => (told = config.sessions))
    settingsGet().then(
      // An unreadable `config.toml`: the defaults.
      ({ config }) => (told ??= config?.sessions ?? DEFAULTS),
      () => (told ??= DEFAULTS),
    )
    return () => void changed.then((stop) => stop())
  })

  let played = $derived(playedText(session.seconds))
  let meta = $derived(
    [
      session.games.length === 1 ? gameLabel(session.games[0].game) : null,
      timesText(session),
      played && t('sessions.time_played', { time: played }),
      countsText(session),
    ]
      .filter(Boolean)
      .join(' · '),
  )
</script>

<div class="sh" data-part="session-page">
  <button class="back" data-part="session-back" onclick={onback}><Icon name="back" size={14} />{t('sessions.title')}</button>
  <div class="who" data-part="session-identity">
    <div class="text" data-part="session-heading">
      <h1 class="display" data-part="session-title">{dayText(session)}</h1>
      <p class="meta" data-part="session-meta">{meta}</p>
    </div>
    <button class="btn" data-part="session-share-button" bind:this={shareButton} onclick={() => (sharing = true)}
      ><Icon name="share" size={14} />{t('sessions.share.open')}</button
    >
  </div>
  {#if told}
    <SessionTimeline {session} look={told.look} onlook={(look) => void setLook(look)} {onpoint} />
  {/if}
  {#if error}<p class="error" data-part="session-look-error" role="alert">{error}</p>{/if}
</div>

{#if sharing && told}
  <ShareDialog
    {session}
    look={told.look}
    sound={told.recap_sound}
    onclose={() => {
      sharing = false
      shareButton?.focus()
    }}
  />
{/if}

<style>
  @layer windows11 {
    .sh {
      padding: 14px 32px 0;
    }

    .back {
      display: inline-flex;
      align-items: center;
      gap: 4px;
      height: 28px;
      padding: 0 8px 0 4px;
      margin-left: -4px;
      border: 0;
      border-radius: var(--radius-ctl);
      background: transparent;
      color: var(--mut);
      font-size: 13px;
    }

    .back:hover,
    .back:focus-visible {
      background: var(--sub);
      color: var(--tx);
    }

    .who {
      display: flex;
      align-items: center;
      gap: 16px;
      margin-top: 8px;
    }

    .text {
      flex: 1;
      min-width: 0;
    }

    h1 {
      margin: 0;
      font-size: 28px;
      line-height: 36px;
    }

    .error {
      margin: 6px 0 0;
      color: var(--danger);
      font-size: 13px;
    }

    .meta {
      margin: 2px 0 0;
      color: var(--mut);
      font-size: 13px;
    }
  }
</style>
