<script lang="ts">
  import { tick, untrack } from 'svelte'

  import { gameLabel } from '../games/tiles'
  import { formatTime } from '../lib/format'
  import { formatNumber, t } from '../lib/i18n.svelte'
  import Icon from '../lib/Icon.svelte'
  import Select from '../lib/Select.svelte'
  import type { SessionDetail, SessionLook } from '../lib/types'
  import Thumb from '../library/Thumb.svelte'
  import { LOOK_NAMES } from './looks'
  import { filmOf } from './looks/film'
  import { PAPER } from './looks/polaroids'
  import { density } from './looks/story'
  import { bars, hung, localMs, pointLabel, sameEvening, within, zoomTo, type Hung, type Span } from './sessions'

  // The timeline of a session: a bar per stretch of a game, a point per
  // media (a number: several), drawn by one of three looks. Film: a strip of
  // pictures; Polaroids: photos on a string; both tied to their time.
  // Skyline: a curve, higher where more was captured, a mark on it per media
  // (round: a clip, square: a screenshot). It plays once when a session
  // opens. The mouse or the focus on a point shows its picture and its time; a click
  // shows its media in the list below, or goes nearer when they are several
  // (Escape or the button: the whole session). One tab stop, then the arrows.
  let {
    session,
    look,
    onlook,
    onpoint,
  }: {
    session: SessionDetail
    look: SessionLook
    onlook: (look: SessionLook) => void
    onpoint: (id: number) => void
  } = $props()

  /// The points of the curve of Skyline, and its size in its own units.
  const STEPS = 160
  const CURVE = { width: 1000, height: 100 }
  /// How long the ties between the line and the pictures are, in pixels.
  const TIE = 14
  /// How long it plays, in ms (the last point comes then).
  const PLAY_MS = 2200
  /// How long the points take to come apart, in ms.
  const ZOOM_MS = 320
  /// A part shorter than this is told to the second.
  const EXACT_MS = 5 * 60_000

  let width = $state(0)
  let track = $state<HTMLElement>()
  /// The part of the session shown; `null`: all of it.
  let zoom = $state.raw<Span | null>(null)
  /// Where the points come from after a zoom, in pixels; `null` once there.
  let from = $state<number | null>(null)
  let view = $derived.by(() => {
    const part = zoom && within(session, zoom)
    // Its media may have been deleted since.
    return part?.media.length ? part : session
  })
  let exact = $derived(view !== session && localMs(view.end) - localMs(view.start) < EXACT_MS)
  let shownBars = $derived(bars(view))
  let shownPoints = $derived(width ? hung(view, width, look) : [])
  /// The games of the legend, with the colour of their bars.
  let legend = $derived([...new Map(bars(session).map((bar) => [bar.game, bar.tone]))])

  let heights = $derived(look === 'skyline' ? density(view, STEPS) : [])
  let curve = $derived.by(() => {
    const at = (v: number, i: number) => `${((i / (STEPS - 1)) * CURVE.width).toFixed(1)} ${((1 - v) * CURVE.height).toFixed(1)}`
    return `M0 ${CURVE.height}L${heights.map(at).join('L')}L${CURVE.width} ${CURVE.height}Z`
  })
  /// How high the curve is at `left` %, from 0 to 1.
  const heightAt = (left: number) => heights[Math.round((left / 100) * (STEPS - 1))] ?? 0

  /// It plays when a session opens, not when the one shown is read again.
  let playing = $state(true)
  let opened: SessionDetail | null = null
  $effect.pre(() => {
    const next = session
    untrack(() => {
      const again = opened && sameEvening(opened, next)
      opened = next
      if (again) return
      playing = true
      zoom = null
      from = null
    })
  })
  $effect(() => {
    if (!playing || !width) return
    const over = setTimeout(() => (playing = false), PLAY_MS + 200)
    return () => clearTimeout(over)
  })

  /// The point whose picture shows, and the one the tab key reaches.
  let tip = $state<number | null>(null)
  let stop = $state(0)
  let tipped = $derived(tip === null ? undefined : shownPoints[tip])
  let tabStop = $derived(Math.min(stop, shownPoints.length - 1))

  $effect(() => {
    if (from === null) return
    const over = setTimeout(() => (from = null), ZOOM_MS + 50)
    return () => clearTimeout(over)
  })

  function open(point: Hung) {
    const span = point.items.length > 1 ? zoomTo(view, point.items, width, look) : null
    if (!span) return onpoint(point.items[0].id)
    void show(span, point.x, point.items[0].id)
  }

  /// All of the session again, on the point the part shown was in.
  function whole() {
    const { id } = view.media[0]
    const point = hung(session, width, look).find(({ items }) => items.some((item) => item.id === id))
    void show(null, point?.x ?? width / 2, id)
  }

  /// The focus goes to the point of the media `id`: the one clicked, or the
  /// button, may be gone.
  async function show(span: Span | null, x: number, id: number) {
    playing = false
    zoom = span
    from = x
    await tick()
    stop = Math.max(0, shownPoints.findIndex(({ items }) => items.some((item) => item.id === id)))
    await tick()
    track?.querySelectorAll<HTMLElement>('.point')[stop]?.focus({ preventScroll: true })
    tip = null
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === 'Escape' && (tip !== null || view !== session)) {
      event.preventDefault()
      event.stopPropagation()
      if (tip !== null) tip = null
      else whole()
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

<div class="timeline {look}" class:playing class:zooming={from !== null} data-part="session-timeline" style:--play="{PLAY_MS}ms" style:--zoom="{ZOOM_MS}ms" style:--paper={PAPER} style:--film={filmOf('var(--main)')}>
  <div class="top" data-part="session-timeline-top">
    {#if legend.length > 1}
      <ul class="legend" data-part="session-legend">
        {#each legend as [game, tone] (game)}
          <li data-part="session-legend-item"><span class="swatch tone{tone}" data-part="session-legend-colour"></span>{gameLabel(game)}</li>
        {/each}
      </ul>
    {/if}
    {#if view !== session}
      <button class="btn whole" data-part="session-whole" onclick={whole}><Icon name="back" size={14} />{t('sessions.whole')}</button>
    {/if}
    <span class="looks" data-part="session-look">
      <Select label={t('sessions.share.look')} value={look} options={LOOK_NAMES.map((value) => ({ value, label: t(`sessions.look.${value}`) }))} onchange={onlook} />
    </span>
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div class="track" data-part="session-track" role="group" aria-label={t('sessions.timeline')} bind:clientWidth={width} bind:this={track} onkeydown={keydown}>
    {#if look === 'skyline'}
      <svg class="curve" data-part="session-curve" viewBox="0 0 {CURVE.width} {CURVE.height}" preserveAspectRatio="none" aria-hidden="true">
        {#each shownBars as bar, i (i)}
          <svg x={bar.left * 10} width={bar.width * 10} height={CURVE.height} viewBox="{bar.left * 10} 0 {Math.max(bar.width * 10, 0.1)} {CURVE.height}" preserveAspectRatio="none">
            <path class="tone{bar.tone}" d={curve} />
          </svg>
        {/each}
      </svg>
    {:else}
      {#if look === 'film'}<span class="strip" data-part="session-strip" aria-hidden="true"></span>{/if}
      <svg class="ties" data-part="session-ties" aria-hidden="true">
        {#each shownPoints as point (point.items[0].id)}
          <path style:--at={point.left / 100} d="M{(point.left / 100) * width} 0L{point.x} {TIE}" />
        {/each}
      </svg>
    {/if}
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
        class:nearer={point.items.length > 1 && zoomTo(view, point.items, width, look) !== null}
        style:left="{point.x}px"
        style:--at={point.left / 100}
        style:--from="{(from ?? point.x) - point.x}px"
        style:--high={heightAt(point.left)}
        style:--tilt="{((point.items[0].id * 37) % 7) - 3}deg"
        aria-label={pointLabel(point, exact)}
        tabindex={i === tabStop ? 0 : -1}
        onmouseenter={() => (tip = i)}
        onmouseleave={() => (tip = null)}
        onfocus={() => {
          stop = i
          tip = i
        }}
        onblur={() => (tip = null)}
        onclick={() => open(point)}
      >
        {#if look !== 'skyline'}
          <span class="frame" data-part="session-frame"><Thumb item={point.items[0]} near icon={16} /></span>
        {/if}
        {#if point.items.length > 1}<span class="count" data-part="session-count">{formatNumber(point.items.length)}</span>{/if}
      </button>
    {/each}
    {#if tipped}
      <div class="tip" data-part="session-tip" style:left="clamp(90px, {tipped.x}px, calc(100% - 90px))" aria-hidden="true">
        {#key tipped.items[0].id}
          <span class="picture" data-part="session-tip-picture"><Thumb item={tipped.items[0]} near /></span>
        {/key}
        {pointLabel(tipped, exact)}
      </div>
    {/if}
  </div>
  <div class="ends" data-part="session-ends"><span>{formatTime(view.start, exact)}</span><span>{formatTime(view.end, exact)}</span></div>
</div>

<style>
  /* Where the script puts the bars and the points. */
  @layer base {
    .track {
      position: relative !important;
    }

    .bar,
    .point,
    .tip,
    .strip,
    .ties,
    .curve {
      position: absolute !important;
    }
  }

  @layer windows11 {
    .timeline {
      margin-top: 12px;
    }

    .top {
      display: flex;
      align-items: center;
      gap: 16px;
      margin-bottom: 10px;
    }

    .legend {
      display: flex;
      flex-wrap: wrap;
      gap: 4px 16px;
      margin: 0;
      padding: 0;
      list-style: none;
      font-size: 13px;
    }

    .legend li {
      display: flex;
      align-items: center;
      gap: 6px;
    }

    .looks,
    .whole {
      margin-left: auto;
    }

    .whole + .looks {
      margin-left: 0;
    }

    .swatch {
      width: 10px;
      height: 10px;
      border-radius: 3px;
    }

    .tone0 {
      --tone: var(--acc);
    }

    .tone1 {
      --tone: color-mix(in srgb, var(--acc) 45%, var(--tx));
    }

    .tone2 {
      --tone: color-mix(in srgb, var(--acc) 50%, var(--main));
    }

    .tone3 {
      --tone: color-mix(in srgb, var(--acc) 25%, var(--dim));
    }

    .swatch,
    .bar {
      background: var(--tone);
    }

    .track {
      margin: 0 9px;
    }

    .bar {
      height: 6px;
      min-width: 6px;
      border-radius: 3px;
    }

    .bar.guessed {
      opacity: .45;
    }

    .point {
      padding: 0;
      border: 0;
      cursor: pointer;
    }

    .point.nearer {
      cursor: zoom-in;
    }

    .point:hover,
    .point:focus-visible {
      z-index: 1;
    }

    .frame {
      position: relative;
      display: block;
      width: 100%;
      aspect-ratio: 16 / 9;
      overflow: hidden;
      background: var(--sub);
    }

    .count {
      display: grid;
      place-items: center;
      min-width: 18px;
      height: 18px;
      padding: 0 4px;
      border-radius: 9px;
      background: var(--acc);
      color: var(--on-acc);
      font-size: 11px;
      font-weight: 600;
      line-height: 1;
    }

    .film .count,
    .polaroids .count {
      position: absolute;
      top: 3px;
      right: 3px;
    }

    .ties {
      left: 0;
      width: 100%;
      height: 14px;
      overflow: visible;
      pointer-events: none;
    }

    .ties path {
      fill: none;
      stroke: var(--line-strong);
      stroke-width: 1.5;
    }

    /* Film: the strip under the line of the times. */
    .film .track {
      height: 92px;
    }

    .film .ties {
      top: 6px;
    }

    .strip {
      inset: 20px -6px 0;
      border-radius: 6px;
      background:
        repeating-linear-gradient(90deg, transparent 0 5px, var(--dim) 5px 11px, transparent 11px 16px) 0 4px / 100% 4px no-repeat,
        repeating-linear-gradient(90deg, transparent 0 5px, var(--dim) 5px 11px, transparent 11px 16px) 0 calc(100% - 4px) / 100% 4px no-repeat,
        var(--film);
    }

    .film .point {
      top: 33px;
      width: 82px;
      margin-left: -41px;
      border-radius: 3px;
    }

    .film .frame {
      border-radius: 3px;
    }

    /* Polaroids: the line of the times is the string. */
    .polaroids .track {
      height: 86px;
    }

    .polaroids .bar {
      height: 3px;
    }

    .polaroids .ties {
      top: 3px;
    }

    .polaroids .point {
      top: 16px;
      width: 68px;
      margin-left: -34px;
      padding: 4px 4px 11px;
      border-radius: 2px;
      background: var(--paper);
      box-shadow: var(--shadow);
      rotate: var(--tilt);
      transform-origin: 50% 0;
    }

    /* Skyline: marks on the curve. */
    .skyline .track {
      height: 84px;
    }

    .curve {
      inset: 8px 0 6px;
      width: 100%;
      height: 70px;
    }

    .curve path {
      fill: var(--tone);
      opacity: .5;
    }

    .skyline .bar {
      top: 78px;
    }

    .skyline .point {
      top: calc(8px + 70px * (1 - var(--high)));
      width: 14px;
      height: 14px;
      margin: -7px 0 0 -7px;
      display: grid;
      place-items: center;
      border: 2px solid var(--main);
      border-radius: 50%;
      background: var(--tx);
      color: var(--main);
    }

    .skyline .point.shot {
      border-radius: 4px;
    }

    .skyline .point.many {
      width: 20px;
      height: 20px;
      margin: -10px 0 0 -10px;
    }

    .skyline .count {
      min-width: 0;
      height: auto;
      padding: 0;
      background: none;
      color: inherit;
    }

    .skyline .point:hover,
    .skyline .point:focus-visible {
      background: var(--acc);
      color: var(--on-acc);
    }

    .film .point:hover,
    .polaroids .point:hover {
      outline: 2px solid var(--acc);
      outline-offset: 1px;
    }

    .point:focus-visible {
      outline: 2px solid var(--tx);
      outline-offset: 1px;
    }

    .tip {
      z-index: 5;
      top: calc(100% + 6px);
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
      margin-top: 4px;
      color: var(--mut);
      font-size: 12.5px;
    }

    /* The evening goes by once: the line, then each media at its time. */
    @media (prefers-reduced-motion: no-preference) {
      .playing .bar,
      .playing .curve,
      .playing .strip {
        animation: unroll calc(var(--play) * .8) cubic-bezier(.3, 0, .4, 1) backwards;
      }

      .playing .point {
        animation: arrive 360ms cubic-bezier(.2, .8, .3, 1.2) calc(var(--at) * var(--play) * .8) backwards;
      }

      .playing .ties path {
        animation: appear 300ms ease calc(var(--at) * var(--play) * .8) backwards;
      }

      /* Nearer: the media come apart from the point they were. */
      .zooming .point {
        animation: apart var(--zoom) cubic-bezier(.2, .8, .3, 1) backwards;
      }

      .zooming .ties,
      .zooming .bar,
      .zooming .curve {
        animation: appear var(--zoom) ease backwards;
      }
    }

    @keyframes unroll {
      from {
        clip-path: inset(0 100% 0 0);
      }

      to {
        clip-path: inset(0);
      }
    }

    @keyframes arrive {
      from {
        opacity: 0;
        translate: 0 -10px;
        scale: .8;
      }
    }

    @keyframes apart {
      from {
        opacity: 0;
        translate: var(--from) 0;
        scale: .8;
      }
    }

    @keyframes appear {
      from {
        opacity: 0;
      }
    }
  }
</style>
