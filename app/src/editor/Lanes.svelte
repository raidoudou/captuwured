<script lang="ts">
  import Icon from '../lib/Icon.svelte'
  import { formatNumber, t } from '../lib/i18n.svelte'
  import type { AudioMode, EditState, TrackView } from '../lib/types'
  import {
    activeMode,
    SEPARATE_TRACKS,
    setAudioMode,
    setGain,
    setMuted,
    setNormalize,
    type GainTrack,
  } from './edit'
  import FadeSelect from './FadeSelect.svelte'
  import { type Ranges } from './timeline'
  import { whole, type Shown } from './zoom'

  // The sound (mockup B): « Son d'origine | Pistes séparées », then one line
  // per track of the clip: name, mute, volume from 0 to 200 %, waveform
  // aligned on the timeline above (same column). While a volume slider
  // moves, only the gains of the player change (`onlive`); the change is
  // given when it is let go (`oncommit`), as a click on mute or on the mode.
  // Without Jeu, Voix nor Micro, no picker (« Son d'origine » only); without
  // Mix, « Pistes séparées » only. The page leaves this out for a clip
  // without sound.
  let {
    tracks,
    edit,
    ranges,
    duration,
    part = whole(duration),
    oncommit,
    onlive,
  }: {
    tracks: TrackView[]
    edit: EditState
    ranges: Ranges
    duration: number
    /// The part of the clip the timeline above shows.
    part?: Shown
    /// `merge`: the steps of an arrow key on one slider make one change.
    oncommit: (next: EditState, merge?: string) => void
    onlive: (track: GainTrack, gain: number) => void
  } = $props()

  /// The last slider moved by the keyboard (its `change` comes at each step).
  let keyed: GainTrack | null = null

  let names: Record<GainTrack, string> = $derived({
    mix: t('profile.track.mix'),
    game: t('profile.track.game'),
    voice: t('editor.sound.voice'),
    mic: t('profile.track.mic'),
  })
  let modes: { value: AudioMode; label: string }[] = $derived([
    { value: 'original', label: t('editor.sound.original') },
    { value: 'separate', label: t('editor.sound.separate') },
  ])
  /// `63 %` as the language writes a percent.
  const percentText = (percent: number) => formatNumber(percent / 100, { style: 'percent' })

  /// The editable tracks of the clip, in order (never « Jeu + Voix + Micro »).
  let lanes = $derived(
    tracks.filter((t): t is TrackView & { track: GainTrack } => t.track !== 'gvm'),
  )
  let present = $derived(lanes.map((t) => t.track))
  let hasMix = $derived(present.includes('mix'))
  let hasSeparate = $derived(SEPARATE_TRACKS.some((t) => present.includes(t)))
  let mode = $derived(activeMode(edit.audio.mode, present))
  /// In « Pistes séparées » the Mix is not heard: its line goes. In « Son
  /// d'origine » the separate tracks stay, dimmed: touching one switches.
  let shown = $derived(lanes.filter((t) => mode === 'original' || t.track !== 'mix'))
  /// The value of a slider being moved, in %.
  let sliding = $state<{ track: GainTrack; percent: number } | null>(null)

  const heard = (track: GainTrack) => (mode === 'original' ? track === 'mix' : track !== 'mix')

  function percentOf(track: GainTrack): number {
    return sliding?.track === track ? sliding.percent : Math.round(edit.audio[track].gain * 100)
  }

  function slide(track: GainTrack, percent: number): void {
    sliding = { track, percent }
    onlive(track, percent / 100)
  }

  function letGo(track: GainTrack, percent: number): void {
    sliding = null
    oncommit(setGain(edit, track, percent / 100), keyed === track ? `gain-${track}` : undefined)
  }

  /// Draws the part `shown` of `levels` (0..255 over the whole clip) as bars,
  /// in the color of the canvas (`color` of its CSS); what the copy leaves
  /// out is fainter.
  function draw(canvas: HTMLCanvasElement, levels: number[], kept: Ranges, shown: Shown): void {
    const ratio = window.devicePixelRatio || 1
    const width = canvas.clientWidth
    const height = canvas.clientHeight
    canvas.width = Math.round(width * ratio)
    canvas.height = Math.round(height * ratio)
    const g = canvas.getContext('2d')
    if (!g || width === 0 || levels.length === 0 || duration <= 0) return
    g.scale(ratio, ratio)
    g.fillStyle = getComputedStyle(canvas).color
    const BAR = 2
    const PITCH = 3
    const msAt = (x: number) => shown.from + (x / width) * (shown.to - shown.from)
    const levelAt = (x: number) => Math.floor((msAt(x) / duration) * levels.length)
    for (let x = 0; x < width; x += PITCH) {
      const from = levelAt(x)
      const to = Math.max(from + 1, levelAt(x + PITCH))
      let level = 0
      for (let i = from; i < to && i < levels.length; i++) level = Math.max(level, levels[i])
      const ms = msAt(x + BAR / 2)
      const inside = kept.some(([a, b]) => ms >= a && ms < b)
      const h = Math.max(1, (level / 255) * (height - 6))
      g.globalAlpha = inside ? 1 : 0.3
      g.fillRect(x, (height - h) / 2, BAR, h)
    }
  }

  /// Keeps the waveform drawn: at its size, in the colors of the theme.
  function wave(canvas: HTMLCanvasElement, args: { levels: number[]; kept: Ranges; shown: Shown }) {
    let current = args
    const redraw = () => draw(canvas, current.levels, current.kept, current.shown)
    const sized = new ResizeObserver(redraw)
    sized.observe(canvas)
    const themed = new MutationObserver(redraw)
    themed.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] })
    redraw()
    return {
      update(next: { levels: number[]; kept: Ranges; shown: Shown }) {
        current = next
        redraw()
      },
      destroy() {
        sized.disconnect()
        themed.disconnect()
      },
    }
  }
</script>

<section class="lanes" data-part="lanes" aria-labelledby="son-t">
  <div class="head" data-part="lanes-header">
    <div class="side">
      <span class="lbl" data-part="lanes-label" id="son-t">{t('editor.sound.label')}</span>
    </div>
    <div class="modes" data-part="lanes-options">
      {#if hasMix && hasSeparate}
        <div class="seg" data-part="audio-mode-picker" role="radiogroup" aria-labelledby="son-t">
          {#each modes as option (option.value)}
            <label data-part="audio-mode-option" class:on={mode === option.value}>
              <input
                class="visually-hidden"
                type="radio"
                name="audio-mode"
                value={option.value}
                checked={mode === option.value}
                onchange={() => oncommit(setAudioMode(edit, option.value))}
              />{option.label}
            </label>
          {/each}
        </div>
      {:else}
        <span class="only">{hasMix ? t('editor.sound.original') : t('editor.sound.separate')}</span>
      {/if}
      {#if mode === 'separate' && hasMix}
        <span class="note">{t('editor.sound.separate_note')}</span>
      {/if}
      <span class="grow"></span>
      <FadeSelect {edit} {oncommit} />
      <label class="opt norm" data-part="normalize">
        {t('editor.sound.normalize')}
        <input
          type="checkbox"
          role="switch"
          class="tg"
          checked={edit.normalize}
          aria-describedby="norm-d"
          onchange={(e) => oncommit(setNormalize(edit, e.currentTarget.checked))}
        />
      </label>
      <span class="visually-hidden" id="norm-d">{t('editor.sound.normalize_note')}</span>
    </div>
  </div>

  {#each shown as lane (lane.track)}
    {@const track = lane.track}
    {@const muted = edit.audio[track].muted}
    {@const percent = percentOf(track)}
    <div class="lane {track}" data-part="lane" class:idle={!heard(track)} class:muted>
      <div class="side" data-part="lane-controls">
        <span class="nm" data-part="lane-name"><span class="dot" data-part="lane-dot"></span>{names[track]}</span>
        <button
          class="mute"
          data-part="lane-mute"
          class:on={muted}
          aria-pressed={muted}
          aria-label={muted
            ? t('editor.sound.unmute_label', { track: names[track] })
            : t('editor.sound.mute_label', { track: names[track] })}
          title={muted ? t('editor.sound.unmute') : t('editor.sound.mute')}
          onclick={() => oncommit(setMuted(edit, track, !muted))}
        >
          <Icon name={muted ? 'muted' : 'speaker'} size={14} />
        </button>
        <div class="v">
          <input
            class="vol"
            data-part="lane-volume"
            type="range"
            min="0"
            max="200"
            step="1"
            value={percent}
            style:--fill="{percent / 2}%"
            aria-label={t('editor.sound.volume_label', { track: names[track] })}
            aria-valuetext={percentText(percent)}
            onkeydown={() => (keyed = track)}
            onpointerdown={() => (keyed = null)}
            oninput={(e) => slide(track, Number(e.currentTarget.value))}
            onchange={(e) => letGo(track, Number(e.currentTarget.value))}
          />
          <span class="pct" data-part="lane-volume-value">{muted ? t('editor.sound.muted') : percentText(percent)}</span>
        </div>
      </div>
      <canvas class="wave" data-part="lane-wave" use:wave={{ levels: lane.waveform, kept: ranges, shown: part }} aria-hidden="true"></canvas>
    </div>
  {/each}
</section>

<style>
  @layer windows11 {
    .lanes {
      display: flex;
      flex-direction: column;
      gap: 6px;
      margin-top: 10px;
    }

    .head,
    .lane {
      display: grid;
      grid-template-columns: 170px 1fr;
      gap: 10px;
      align-items: center;
    }

    .lbl {
      font-size: 11.5px;
      font-weight: 600;
      letter-spacing: 0.01em;
      color: var(--dim);
    }

    .modes {
      display: flex;
      align-items: center;
      gap: 12px;
      min-width: 0;
    }

    .seg {
      display: inline-flex;
      background: var(--sub);
      border: 1px solid var(--line);
      border-radius: 6px;
      padding: 2px;
    }

    .seg label {
      padding: 2px 10px;
      border-radius: var(--radius-ctl);
      font-size: 12px;
      color: var(--mut);
      cursor: pointer;
      white-space: nowrap;
    }

    .seg label:hover,
    .seg label:has(input:focus-visible) {
      color: var(--tx);
    }

    .seg label.on {
      background: var(--card);
      color: var(--tx);
      box-shadow: var(--shadow);
      font-weight: 600;
    }

    .seg label:has(input:focus-visible) {
      outline: 2px solid var(--acc);
      outline-offset: 1px;
    }

    .only,
    .note {
      font-size: 12px;
      color: var(--dim);
    }

    .grow {
      flex: 1;
    }

    .opt {
      font-size: 12.5px;
      color: var(--mut);
      white-space: nowrap;
    }

    .norm {
      display: inline-flex;
      align-items: center;
      gap: 8px;
      margin-left: 6px;
      cursor: pointer;
    }

    .lane .side {
      display: grid;
      grid-template-columns: 1fr 26px;
      gap: 4px 6px;
      align-items: center;
    }

    .lane.idle .side,
    .lane.idle .wave {
      opacity: 0.55;
    }

    .nm {
      display: flex;
      align-items: center;
      gap: 8px;
      font-size: 12.5px;
      min-width: 0;
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
    }

    .dot {
      width: 8px;
      height: 8px;
      border-radius: 2px;
      flex: none;
      background: var(--c);
    }

    .lane.mix {
      --c: var(--trk-mix);
    }

    .lane.game {
      --c: var(--trk-game);
    }

    .lane.voice {
      --c: var(--trk-voice);
    }

    .lane.mic {
      --c: var(--trk-mic);
    }

    .mute {
      width: 26px;
      height: 24px;
      border-radius: var(--radius-ctl);
      border: 1px solid var(--line);
      background: var(--field);
      color: var(--mut);
      display: grid;
      place-items: center;
    }

    .mute:hover,
    .mute:focus-visible {
      color: var(--tx);
    }

    .mute.on {
      background: var(--danger-bg);
      border-color: var(--danger);
      color: var(--danger);
    }

    .v {
      grid-column: 1 / -1;
      display: grid;
      grid-template-columns: 1fr 40px;
      gap: 8px;
      align-items: center;
    }

    .pct {
      font-size: 11.5px;
      color: var(--mut);
      text-align: right;
      white-space: nowrap;
    }

    .vol {
      appearance: none;
      width: 100%;
      height: 16px;
      margin: 0;
      background: transparent;
      cursor: pointer;
    }

    .vol::-webkit-slider-runnable-track {
      height: 4px;
      border-radius: 2px;
      background: linear-gradient(to right, var(--acc) var(--fill), var(--line-strong) var(--fill));
    }

    .lane.muted .vol::-webkit-slider-runnable-track {
      background: linear-gradient(to right, var(--dim) var(--fill), var(--line-strong) var(--fill));
    }

    .vol::-webkit-slider-thumb {
      appearance: none;
      width: 16px;
      height: 16px;
      margin-top: -6px;
      border-radius: 50%;
      background: var(--acc);
      border: 4px solid var(--card);
      box-shadow: 0 0 0 1px var(--line-strong);
    }

    .vol:focus-visible {
      outline-offset: 2px;
    }

    .wave {
      display: block;
      width: 100%;
      height: 32px;
      border-radius: var(--radius-ctl);
      background: var(--field);
      color: var(--c);
    }

    .lane.muted .wave {
      opacity: 0.3;
    }
  }
</style>
