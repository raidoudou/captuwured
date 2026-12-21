<script lang="ts">
  import { gameLabel } from '../games/tiles'
  import { t } from '../lib/i18n.svelte'
  import Icon from '../lib/Icon.svelte'
  import type { SessionDetail } from '../lib/types'
  import { countsText, dayText, playedText, timesText } from './sessions'
  import SessionTimeline from './SessionTimeline.svelte'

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
  </div>
  <SessionTimeline {session} {onpoint} />
</div>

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
