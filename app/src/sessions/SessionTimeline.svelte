<script lang="ts">
  import { gameLabel } from '../games/tiles'
  import { formatTime } from '../lib/format'
  import { formatNumber, t } from '../lib/i18n.svelte'
  import type { SessionDetail } from '../lib/types'
  import Thumb from '../library/Thumb.svelte'
  import { bars, pointLabel, points } from './sessions'

  // The timeline of a session: a bar per stretch of a game, a point per
  // media (round: a clip, square: a screenshot, a number: several). The
  // mouse or the focus on a point shows its picture and its time; a click
  // shows its media in the list below. One tab stop, then the arrows.
  let { session, onpoint }: { session: SessionDetail; onpoint: (id: number) => void } = $props()

  let width = $state(0)
  let track = $state<HTMLElement>()
  let shownBars = $derived(bars(session))
  let shownPoints = $derived(width ? points(session, width) : [])
  /// The games of the legend, with the colour of their bars.
  let legend = $derived([...new Map(shownBars.map((bar) => [bar.game, bar.tone]))])

  /// The point whose picture shows, and the one the tab key reaches.
  let tip = $state<number | null>(null)
  let stop = $state(0)
  let tipped = $derived(tip === null ? undefined : shownPoints[tip])
  let tabStop = $derived(Math.min(stop, shownPoints.length - 1))

  function keydown(event: KeyboardEvent) {
    if (event.key === 'Escape' && tip !== null) {
      event.preventDefault()
      event.stopPropagation()
      tip = null
      return
    }
    const last = shownPoints.length - 1
    const next = { ArrowLeft: tabStop - 1, ArrowRight: tabStop + 1, Home: 0, End: last }[event.key]
    if (next === undefined) return
    event.preventDefault()
    stop = Math.max(0, Math.min(last, next))
    track?.querySelectorAll<HTMLElement>('.point')[stop]?.focus()
  }
</script>

<div class="timeline" data-part="session-timeline">
  {#if legend.length > 1}
    <ul class="legend" data-part="session-legend">
      {#each legend as [game, tone] (game)}
        <li data-part="session-legend-item"><span class="swatch tone{tone}" data-part="session-legend-colour"></span>{gameLabel(game)}</li>
      {/each}
    </ul>
  {/if}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div class="track" data-part="session-track" role="group" aria-label={t('sessions.timeline')} bind:clientWidth={width} bind:this={track} onkeydown={keydown}>
    {#each shownBars as bar, i (i)}
      <span
        class="bar tone{bar.tone}"
        data-part="session-bar"
        class:guessed={!bar.recorded}
        style:left="{bar.left}%"
        style:width="{bar.width}%"
      ></span>
    {/each}
    {#each shownPoints as point, i (point.items[0].id)}
      <button
        class="point"
        data-part="session-point"
        class:shot={point.items.length === 1 && point.items[0].kind === 'screenshot'}
        class:many={point.items.length > 1}
        style:left="{point.left}%"
        aria-label={pointLabel(point)}
        tabindex={i === tabStop ? 0 : -1}
        onmouseenter={() => (tip = i)}
        onmouseleave={() => (tip = null)}
        onfocus={() => {
          stop = i
          tip = i
        }}
        onblur={() => (tip = null)}
        onclick={() => onpoint(point.items[0].id)}>{point.items.length > 1 ? formatNumber(point.items.length) : ''}</button
      >
    {/each}
    {#if tipped}
      <div class="tip" data-part="session-tip" style:left="clamp(90px, {tipped.left}%, calc(100% - 90px))" aria-hidden="true">
        {#key tipped.items[0].id}
          <span class="picture" data-part="session-tip-picture"><Thumb item={tipped.items[0]} near /></span>
        {/key}
        {pointLabel(tipped)}
      </div>
    {/if}
  </div>
  <div class="ends" data-part="session-ends"><span>{formatTime(session.start)}</span><span>{formatTime(session.end)}</span></div>
</div>

<style>
  /* Where the script puts the bars and the points. */
  @layer base {
    .track {
      position: relative !important;
    }

    .bar,
    .point,
    .tip {
      position: absolute !important;
    }
  }

  @layer windows11 {
    .timeline {
      margin-top: 16px;
    }

    .legend {
      display: flex;
      flex-wrap: wrap;
      gap: 4px 16px;
      margin: 0 0 6px;
      padding: 0;
      list-style: none;
      font-size: 13px;
    }

    .legend li {
      display: flex;
      align-items: center;
      gap: 6px;
    }

    .swatch {
      width: 10px;
      height: 10px;
      border-radius: 3px;
    }

    .tone0 {
      background: var(--acc);
    }

    .tone1 {
      background: color-mix(in srgb, var(--acc) 45%, var(--tx));
    }

    .tone2 {
      background: color-mix(in srgb, var(--acc) 50%, var(--main));
    }

    .tone3 {
      background: color-mix(in srgb, var(--acc) 25%, var(--dim));
    }

    .track {
      height: 28px;
      margin: 0 9px;
    }

    .bar {
      top: 11px;
      height: 6px;
      min-width: 6px;
      border-radius: 3px;
    }

    .bar.guessed {
      opacity: .45;
    }

    .point {
      top: 7px;
      width: 14px;
      height: 14px;
      margin-left: -7px;
      padding: 0;
      border: 2px solid var(--main);
      border-radius: 50%;
      background: var(--tx);
      color: var(--main);
      font-size: 10.5px;
      font-weight: 600;
      line-height: 1;
      cursor: pointer;
    }

    .point.shot {
      border-radius: 4px;
    }

    .point.many {
      top: 5px;
      width: 18px;
      height: 18px;
      margin-left: -9px;
    }

    .point:hover,
    .point:focus-visible {
      z-index: 1;
      background: var(--acc);
      color: var(--on-acc);
    }

    .point:focus-visible {
      outline: 2px solid var(--tx);
      outline-offset: 0;
    }

    .tip {
      z-index: 5;
      top: 32px;
      width: 180px;
      margin-left: -90px;
      padding: 6px 6px 8px;
      display: grid;
      gap: 6px;
      border: 1px solid var(--line);
      border-radius: var(--radius-card);
      background: var(--menu);
      box-shadow: var(--shadow-menu);
      font-size: 12.5px;
      text-align: center;
      pointer-events: none;
    }

    .picture {
      position: relative;
      display: block;
      overflow: hidden;
      aspect-ratio: 16 / 9;
      border-radius: 4px;
      background: var(--sub);
    }

    .ends {
      display: flex;
      justify-content: space-between;
      color: var(--mut);
      font-size: 12.5px;
    }
  }
</style>
