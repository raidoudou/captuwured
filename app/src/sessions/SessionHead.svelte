<script lang="ts">
  import { onMount } from 'svelte'

  import { gameLabel } from '../games/tiles'
  import { onConfigChanged, settingsGet } from '../lib/api'
  import { t } from '../lib/i18n.svelte'
  import Icon from '../lib/Icon.svelte'
  import type { Config, SessionDetail } from '../lib/types'
  import { countsText, dayText, playedText, timesText } from './sessions'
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

  /// The look of the sessions, and whether their video has sound.
  let told = $state<Pick<Config['sessions'], 'look' | 'recap_sound'>>({ look: 'film', recap_sound: true })
  onMount(() => {
    const changed = onConfigChanged((config) => (told = config.sessions))
    settingsGet().then(
      ({ config }) => config && (told = config.sessions),
      // An unreadable `config.toml`: the defaults.
      () => {},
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
  <SessionTimeline {session} {onpoint} />
</div>

{#if sharing}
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

    .meta {
      margin: 2px 0 0;
      color: var(--mut);
      font-size: 13px;
    }
  }
</style>
