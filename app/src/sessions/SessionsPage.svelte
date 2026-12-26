<script lang="ts" module>
  import type { PeriodKind } from '../lib/types'

  /// What the page shows; kept when it is left for a session and back.
  let shown = $state<'evenings' | PeriodKind>('evenings')
  /// Where the list was when a session was opened from it, for the way back.
  let left = 0
</script>

<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { SvelteSet } from 'svelte/reactivity'

  import GameIcon from '../games/GameIcon.svelte'
  import { gameLabel } from '../games/tiles'
  import { onLibraryChanged, sessionsList } from '../lib/api'
  import { formatMonth } from '../lib/format'
  import { t } from '../lib/i18n.svelte'
  import Icon from '../lib/Icon.svelte'
  import type { SessionSummary } from '../lib/types'
  import { nearScreen } from '../library/nearScreen'
  import Thumb from '../library/Thumb.svelte'
  import Segmented from '../settings/Segmented.svelte'
  import PeriodView from './PeriodView.svelte'
  import { byMonth, countsText, dayText, playedText, timesText } from './sessions'

  // The page Sessions: the evenings of play, most recent first, by month (a
  // card opens the page of its session), or the recap of a period.
  let { onopen }: { onopen: (id: string) => void } = $props()

  /// Wait after the last change of the library before reading the list.
  const RELOAD_DELAY_MS = 500

  let sessions = $state.raw<SessionSummary[]>([])
  let loading = $state(true)
  let failure = $state<string | null>(null)
  let months = $derived(byMonth(sessions))
  let scroll = $state<HTMLDivElement>()
  /// The sessions whose card is near the screen: their pictures are asked for.
  const near = new SvelteSet<string>()

  let reading = 0
  async function load() {
    const call = ++reading
    try {
      const list = await sessionsList()
      if (call !== reading) return
      sessions = list
      failure = null
    } catch (e) {
      if (call === reading) failure = String(e)
    } finally {
      if (call === reading) loading = false
    }
    if (call !== reading || !left || shown !== 'evenings') return
    await tick()
    scroll?.scrollTo({ top: left, behavior: 'instant' })
    left = 0
  }

  function open(id: string) {
    left = scroll?.scrollTop ?? 0
    onopen(id)
  }

  onMount(() => {
    let timer: ReturnType<typeof setTimeout> | undefined
    const changed = onLibraryChanged(() => {
      clearTimeout(timer)
      timer = setTimeout(() => void load(), RELOAD_DELAY_MS)
    })
    void load()
    return () => {
      clearTimeout(timer)
      void changed.then((unlisten) => unlisten())
    }
  })

  const meta = (session: SessionSummary) => {
    const played = playedText(session.seconds)
    return [timesText(session), played && t('sessions.time_played', { time: played })].filter(Boolean).join(' · ')
  }
</script>

<div class="page" data-part="sessions-page">
  <div class="head" data-part="sessions-head">
    <h1 class="display" data-part="sessions-title">{t('sessions.title')}</h1>
    <span class="visually-hidden" id="sessions-shown-t">{t('sessions.period.kind')}</span>
    <Segmented
      id="sessions-shown"
      bind:value={shown}
      options={[
        { value: 'evenings', label: t('sessions.period.evenings') },
        { value: 'week', label: t('sessions.period.week') },
        { value: 'month', label: t('sessions.period.month') },
        { value: 'year', label: t('sessions.period.year') },
      ]}
    />
  </div>
  <div class="scroll" data-part="sessions-scroll" data-near-root bind:this={scroll}>
    {#if shown !== 'evenings'}
      <PeriodView kind={shown} {onopen} />
    {:else if loading}
      <p class="muted" data-part="sessions-message" role="status">{t('sessions.loading')}</p>
    {:else if failure}
      <div class="state" data-part="sessions-state">
        <Icon name="warn" size={32} weight={1.2} />
        <h2 class="display" data-part="sessions-state-title">{t('sessions.unavailable')}</h2>
        <p data-part="sessions-state-text">{failure}</p>
        <button class="btn" onclick={() => void load()}>{t('common.retry')}</button>
      </div>
    {:else if !sessions.length}
      <div class="state" data-part="sessions-state">
        <Icon name="sessions" size={32} weight={1.2} />
        <h2 class="display" data-part="sessions-state-title">{t('sessions.empty.title')}</h2>
        <p data-part="sessions-state-text">{t('sessions.empty.text')}</p>
      </div>
    {:else}
      {#each months as { month, sessions: list } (month)}
        <h2 class="month" data-part="sessions-month">{formatMonth(month)}</h2>
        <ul class="list" data-part="sessions-list">
          {#each list as session (session.id)}
            <li data-part="sessions-list-item" use:nearScreen={(isNear) => isNear && near.add(session.id)}>
              <button class="card" data-part="session-card" onclick={() => open(session.id)}>
                <span class="text" data-part="session-card-text">
                  <span class="day" data-part="session-card-day">{dayText(session)}</span>
                  <span class="meta" data-part="session-card-meta">{meta(session)}</span>
                  <span class="games" data-part="session-card-games">
                    {#each session.games as { game, icon } (game)}
                      <span class="game" data-part="session-card-game"><GameIcon {icon} name={gameLabel(game)} size={20} />{gameLabel(game)}</span>
                    {/each}
                  </span>
                  <span class="meta" data-part="session-card-meta">{countsText(session)}</span>
                </span>
                <span class="covers" data-part="session-card-covers">
                  {#each session.covers as item (item.id)}
                    <span class="cover" data-part="session-card-cover"><Thumb {item} near={near.has(session.id)} icon={20} /></span>
                  {/each}
                </span>
              </button>
            </li>
          {/each}
        </ul>
      {/each}
    {/if}
  </div>
</div>

<style>
  @layer windows11 {
    .page {
      flex: 1;
      min-height: 0;
      display: flex;
      flex-direction: column;
    }

    .head {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 8px 16px;
      padding: 22px 32px 0;
    }

    h1 {
      margin: 0;
      font-size: 28px;
      line-height: 36px;
    }

    .scroll {
      flex: 1;
      min-height: 0;
      overflow: auto;
      padding: 6px 32px 32px;
    }

    .muted {
      color: var(--mut);
    }

    .state {
      display: grid;
      justify-items: center;
      gap: 8px;
      max-width: 460px;
      margin: 14vh auto 0;
      color: var(--mut);
      text-align: center;
    }

    .state h2 {
      margin: 0;
      color: var(--tx);
      font-size: 20px;
      line-height: 28px;
    }

    .state p {
      margin: 0 0 8px;
      font-size: 13.5px;
    }

    .month {
      margin: 18px 0 8px;
      font-size: 14px;
      font-weight: 600;
    }

    .list {
      display: grid;
      gap: 8px;
      margin: 0;
      padding: 0;
      list-style: none;
    }

    .card {
      display: flex;
      align-items: center;
      gap: 24px;
      width: 100%;
      padding: 14px 16px;
      border: 1px solid var(--card-line);
      border-radius: var(--radius-card);
      background: var(--card);
      color: var(--tx);
      text-align: left;
    }

    .card:hover {
      background: var(--sub);
    }

    .card:focus-visible {
      outline: 2px solid var(--tx);
      outline-offset: 1px;
    }

    .text {
      flex: 1 0 250px;
      min-width: 0;
      display: grid;
      gap: 4px;
    }

    .day {
      font-size: 16px;
      font-weight: 600;
    }

    .meta {
      color: var(--mut);
      font-size: 13px;
    }

    .games {
      display: flex;
      flex-wrap: wrap;
      gap: 4px 16px;
      font-size: 13.5px;
    }

    .game {
      display: inline-flex;
      align-items: center;
      gap: 6px;
    }

    .covers {
      flex: 0 1 540px;
      min-width: 0;
      display: flex;
      justify-content: flex-end;
      gap: 6px;
    }

    .cover {
      position: relative;
      flex: 0 1 130px;
      min-width: 0;
      overflow: hidden;
      aspect-ratio: 16 / 9;
      border-radius: 5px;
      background: var(--sub);
    }
  }
</style>
