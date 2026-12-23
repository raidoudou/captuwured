<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import { SvelteSet } from 'svelte/reactivity'

  import GameIcon from '../games/GameIcon.svelte'
  import { gameLabel } from '../games/tiles'
  import { libraryOpen, onLibraryChanged, periodRecap, settingsGet } from '../lib/api'
  import { formatDateShort, formatDay, formatDays, formatMonth, formatTakenAt } from '../lib/format'
  import { t, tn } from '../lib/i18n.svelte'
  import Icon from '../lib/Icon.svelte'
  import type { Config, PeriodBucket, PeriodKind, PeriodRecap } from '../lib/types'
  import { nearScreen } from '../library/nearScreen'
  import Thumb from '../library/Thumb.svelte'
  import Counted from './Counted.svelte'
  import { hourText, periodTitle, tick, told, weight } from './period'
  import { proposed } from './picture'
  import { countsText, dayText, playedText } from './sessions'
  import ShareDialog from './ShareDialog.svelte'

  // The recap of a week, a month or a year, in the page Sessions: the last
  // one first, then those before it.
  let { kind, onopen }: { kind: PeriodKind; onopen: (id: string) => void } = $props()

  /// Wait after the last change of the library before reading it again.
  const RELOAD_DELAY_MS = 500
  /// Games listed; the others are few minutes each.
  const GAMES = 8

  let recap = $state.raw<PeriodRecap | null>(null)
  let loading = $state(true)
  let failure = $state<string | null>(null)
  let error = $state<string | null>(null)
  /// The look and the sound of the share dialog, once it is asked.
  let sharing = $state<Pick<Config['sessions'], 'look' | 'recap_sound'> | null>(null)
  let shareButton = $state<HTMLButtonElement>()
  const near = new SvelteSet<number>()

  let reading = 0
  async function load(of: PeriodKind, day: string | null) {
    const call = ++reading
    try {
      const found = await periodRecap(of, day)
      if (call !== reading) return
      recap = found
      failure = null
    } catch (e) {
      if (call === reading) failure = String(e)
    } finally {
      if (call === reading) loading = false
    }
  }
  /// The period shown again; the last one stays the last one.
  const again = (of = kind) => load(of, recap?.next ? recap.to : null)

  // Another kind: the period of that kind around the end of this one.
  $effect(() => {
    const of = kind
    // It reads the recap, which it changes.
    untrack(() => void again(of))
  })

  onMount(() => {
    let timer: ReturnType<typeof setTimeout> | undefined
    const changed = onLibraryChanged(() => {
      clearTimeout(timer)
      timer = setTimeout(() => void again(), RELOAD_DELAY_MS)
    })
    return () => {
      clearTimeout(timer)
      void changed.then((unlisten) => unlisten())
    }
  })

  async function share() {
    const config = await settingsGet().then(
      (view) => view.config,
      () => null,
    )
    sharing = config?.sessions ?? { look: 'film', recap_sound: true }
  }

  async function open(id: number) {
    error = null
    try {
      await libraryOpen(id)
    } catch (e) {
      error = String(e)
    }
  }

  let story = $derived(recap && told(recap))
  let summary = $derived.by(() => {
    if (!recap) return ''
    const fresh = recap.games.filter((game) => game.new).length
    return [
      tn('sessions.period.days', recap.days),
      story && countsText(story),
      fresh > 0 && tn('sessions.period.new_games', fresh),
      recap.favourites > 0 && tn('sessions.period.favourites', recap.favourites),
    ]
      .filter(Boolean)
      .join(' · ')
  })
  let highest = $derived(Math.max(1, ...(recap?.chart ?? []).map(weight)))
  let longest = $derived(Math.max(1, ...(recap?.games ?? []).map((game) => game.seconds ?? 0)))
  let moments = $derived.by(() => {
    const ids = new Set(proposed(recap?.media ?? []))
    return (recap?.media ?? []).filter((item) => ids.has(item.id))
  })

  const captured = (of: { clips: number; screenshots: number }) =>
    [of.clips > 0 && tn('common.clip_count', of.clips), of.screenshots > 0 && tn('sessions.screenshot_count', of.screenshots)]
      .filter(Boolean)
      .join(' · ')

  function bucketText(bucket: PeriodBucket): string {
    const when = kind === 'year' ? formatMonth(bucket.start.slice(0, 7)) : formatDay(`${bucket.start} 00:00`, new Date().getFullYear())
    return [when, bucket.game && gameLabel(bucket.game), playedText(bucket.seconds), bucket.captures > 0 && tn('sessions.period.captures', bucket.captures)]
      .filter(Boolean)
      .join(' · ')
  }
</script>

{#if loading}
  <p class="muted" data-part="sessions-message" role="status">{t('sessions.loading')}</p>
{:else if failure}
  <div class="state" data-part="sessions-state">
    <Icon name="warn" size={32} weight={1.2} />
    <h2 class="display" data-part="sessions-state-title">{t('sessions.unavailable')}</h2>
    <p data-part="sessions-state-text">{failure}</p>
    <button class="btn" onclick={() => void again()}>{t('common.retry')}</button>
  </div>
{:else if !recap}
  <div class="state" data-part="sessions-state">
    <Icon name="sessions" size={32} weight={1.2} />
    <h2 class="display" data-part="sessions-state-title">{t('sessions.period.empty.title')}</h2>
    <p data-part="sessions-state-text">{t('sessions.period.empty.text')}</p>
  </div>
{:else}
  <div class="top" data-part="period-top">
    <button
      class="btn ghost step"
      aria-label={t('sessions.period.previous')}
      title={t('sessions.period.previous')}
      disabled={!recap.previous}
      onclick={() => void load(kind, recap!.previous)}><span class="turn" data-part="period-previous"><Icon name="chevr" size={14} /></span></button
    >
    <button
      class="btn ghost step"
      aria-label={t('sessions.period.next')}
      title={t('sessions.period.next')}
      disabled={!recap.next}
      onclick={() => void load(kind, recap!.next)}><Icon name="chevr" size={14} /></button
    >
    <div class="who" data-part="period-heading" aria-live="polite">
      <h2 class="display title" data-part="period-title">{periodTitle(recap)}</h2>
      <p class="muted" data-part="period-meta">{summary}</p>
    </div>
    <button class="btn" data-part="session-share-button" bind:this={shareButton} disabled={!recap.media.length} onclick={() => void share()}
      ><Icon name="share" size={14} />{t('sessions.period.share')}</button
    >
  </div>

  <dl class="facts" data-part="period-facts">
    {#if playedText(recap.seconds)}
      <div data-part="period-fact">
        <dt data-part="period-fact-name">{t('sessions.period.time')}</dt>
        <dd class="display" data-part="period-fact-value"><Counted value={recap.seconds ?? 0} text={playedText} /></dd>
      </div>
    {/if}
    {#if recap.hour !== null}
      <div data-part="period-fact">
        <dt data-part="period-fact-name">{t('sessions.period.hour')}</dt>
        <dd class="display" data-part="period-fact-value">{hourText(recap.hour)}</dd>
      </div>
    {/if}
    {#if recap.biggest}
      {@const { biggest } = recap}
      <div data-part="period-fact">
        <dt data-part="period-fact-name">{t('sessions.period.biggest')}</dt>
        <dd data-part="period-fact-value">
          <button class="evening" data-part="period-biggest" onclick={() => onopen(biggest.id)}>
            <span class="display" data-part="period-biggest-day">{dayText(biggest)}</span>
            <span class="muted" data-part="period-biggest-meta">{playedText(biggest.seconds) ?? countsText(biggest)}<Icon name="chevr" size={12} /></span>
          </button>
        </dd>
      </div>
    {/if}
  </dl>
  {#if recap.played_since}
    <p class="muted since" data-part="period-since">{t('sessions.period.since', { day: formatDays(recap.played_since, recap.played_since) })}</p>
  {/if}

  <h3 data-part="period-section">{t('sessions.period.chart')}</h3>
  <ol class="chart" data-part="period-chart">
    {#each recap.chart as bucket (bucket.start)}
      <li data-part="period-bucket" title={bucketText(bucket)}>
        <span class="visually-hidden">{bucketText(bucket)}</span>
        <span class="room" data-part="period-bar-room">
          {#if weight(bucket)}
            <span class="bar" class:guessed={!bucket.seconds} data-part="period-bar" style:height="{Math.max(3, (weight(bucket) / highest) * 100)}%"></span>
          {/if}
        </span>
        <span class="tick" data-part="period-tick" aria-hidden="true">{tick(recap.kind, bucket.start)}</span>
      </li>
    {/each}
  </ol>

  <div class="columns" data-part="period-columns">
    <section data-part="period-games">
      <h3 data-part="period-section">{t('sessions.period.games')}</h3>
      <ol class="games" data-part="period-games-list">
        {#each recap.games.slice(0, GAMES) as game (game.game)}
          <li data-part="period-game">
            <GameIcon icon={game.icon} name={gameLabel(game.game)} size={28} />
            <span class="about" data-part="period-game-text">
              <span class="name" data-part="period-game-name"
                ><span class="label" data-part="period-game-label">{gameLabel(game.game)}</span>{#if game.new}<span class="new" data-part="period-game-new"
                    >{t('sessions.period.new')}</span
                  >{/if}<span class="time" data-part="period-game-time">{playedText(game.seconds) ?? captured(game)}</span></span
              >
              {#if game.seconds}
                <span class="gauge" data-part="period-game-gauge"
                  ><span data-part="period-game-share" style:width="{(game.seconds / longest) * 100}%"></span></span
                >
              {/if}
            </span>
          </li>
        {/each}
      </ol>
    </section>
    {#if moments.length}
      <section data-part="period-moments">
        <h3 data-part="period-section">{t('sessions.period.moments')}</h3>
        <ul class="moments" data-part="period-moments-list" data-near-root>
          {#each moments as item (item.id)}
            {@const label = `${gameLabel(item.game)} · ${formatTakenAt(item.taken_at, new Date().getFullYear())}`}
            <li data-part="period-moment" use:nearScreen={(isNear) => isNear && near.add(item.id)}>
              <button data-part="period-moment-open" aria-label={label} title={label} onclick={() => void open(item.id)}>
                <Thumb {item} near={near.has(item.id)} icon={20} />
                <span class="day" data-part="period-moment-day"
                  >{#if item.favourite}<Icon name="star" size={11} />{/if}{formatDateShort(item.taken_at)}</span
                >
              </button>
            </li>
          {/each}
        </ul>
        {#if error}<p class="error" data-part="period-error" role="alert">{error}</p>{/if}
      </section>
    {/if}
  </div>
{/if}

{#if sharing && story}
  <ShareDialog
    session={story}
    look={sharing.look}
    sound={sharing.recap_sound}
    onclose={() => {
      sharing = null
      shareButton?.focus()
    }}
  />
{/if}

<style>
  @layer windows11 {
    .muted {
      margin: 0;
      color: var(--mut);
      font-size: 13px;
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

    .top {
      display: flex;
      align-items: center;
      gap: 4px;
      margin-top: 14px;
    }

    .step {
      width: 32px;
      padding: 0;
      justify-content: center;
    }

    .turn {
      display: grid;
      rotate: 180deg;
    }

    .who {
      flex: 1;
      min-width: 0;
      margin-left: 8px;
    }

    .title {
      margin: 0;
      font-size: 20px;
      line-height: 28px;
    }

    .facts {
      display: flex;
      flex-wrap: wrap;
      gap: 12px 48px;
      margin: 18px 0 0;
      padding: 16px 20px;
      border: 1px solid var(--card-line);
      border-radius: var(--radius-card);
      background: var(--card);
    }

    dt {
      color: var(--mut);
      font-size: 13px;
    }

    dd {
      margin: 0;
      font-size: 24px;
      line-height: 32px;
      font-weight: 600;
    }

    .evening {
      display: flex;
      flex-wrap: wrap;
      align-items: baseline;
      gap: 0 12px;
      margin: 0 -8px;
      padding: 0 8px;
      border: 0;
      border-radius: var(--radius-ctl);
      background: transparent;
      color: inherit;
      font: inherit;
      text-align: left;
    }

    .evening:hover {
      background: var(--sub);
    }

    .evening:focus-visible,
    .moments button:focus-visible {
      outline: 2px solid var(--tx);
      outline-offset: 1px;
    }

    .evening .muted {
      display: inline-flex;
      align-items: center;
      gap: 4px;
      font-weight: 400;
    }

    .since {
      margin-top: 8px;
    }

    h3 {
      margin: 24px 0 10px;
      font-size: 14px;
      font-weight: 600;
    }

    .chart {
      display: flex;
      gap: 3px;
      margin: 0;
      padding: 0;
      list-style: none;
    }

    .chart li {
      flex: 1;
      min-width: 0;
    }

    .room {
      display: flex;
      align-items: flex-end;
      height: 120px;
      border-bottom: 1px solid var(--line-strong);
    }

    .bar {
      width: 100%;
      max-width: 44px;
      margin: 0 auto;
      border-radius: 3px 3px 0 0;
      background: var(--acc);
    }

    .bar.guessed {
      opacity: 0.45;
    }

    li:hover > .room {
      background: var(--sub);
    }

    .tick {
      display: block;
      height: 18px;
      margin-top: 4px;
      color: var(--mut);
      font-size: 12px;
      text-align: center;
      white-space: nowrap;
    }

    .columns {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
      gap: 0 32px;
    }

    .games {
      display: grid;
      gap: 12px;
      margin: 0;
      padding: 0;
      list-style: none;
    }

    .games li {
      display: flex;
      align-items: center;
      gap: 12px;
    }

    .about {
      flex: 1;
      min-width: 0;
      display: grid;
      gap: 5px;
    }

    .name {
      display: flex;
      align-items: center;
      gap: 8px;
      font-size: 13.5px;
    }

    .label {
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }

    .new {
      padding: 0 7px;
      border-radius: 9px;
      background: var(--acc);
      color: var(--on-acc);
      font-size: 11.5px;
      line-height: 18px;
    }

    .time {
      flex: none;
      margin-left: auto;
      color: var(--mut);
    }

    .gauge {
      height: 4px;
      overflow: hidden;
      border-radius: 2px;
      background: var(--sub);
    }

    .gauge span {
      display: block;
      height: 100%;
      border-radius: 2px;
      background: var(--acc);
    }

    .moments {
      display: grid;
      grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
      gap: 8px;
      margin: 0;
      padding: 0;
      list-style: none;
    }

    .moments button {
      position: relative;
      display: block;
      width: 100%;
      aspect-ratio: 16 / 9;
      padding: 0;
      overflow: hidden;
      border: 0;
      border-radius: 6px;
      background: var(--sub);
    }

    .day {
      position: absolute;
      left: 6px;
      bottom: 6px;
      display: inline-flex;
      align-items: center;
      gap: 4px;
      padding: 1px 7px;
      border-radius: 4px;
      background: var(--mica);
      color: var(--tx);
      font-size: 12px;
    }

    .error {
      margin: 8px 0 0;
      color: var(--danger);
      font-size: 13px;
    }
  }
</style>