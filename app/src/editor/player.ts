// The player of the editor: the clip's video in a muted `<video>`, and each
// audio track in an `<audio>` of its own → `MediaElementAudioSourceNode` →
// `GainNode` (0 to 2) → the output of the settings. The `<audio>` follow the video's clock:
// aligned after every jump, pause or start, then checked every 200 ms while
// playing (`syncAction`). The removed passages are skipped as the frames come
// (`requestVideoFrameCallback`), and playing stops at the end of what is kept.

import { followOutput, type Following } from '../lib/audioDevices'
import type { GainTrack } from './edit'
import { nextKeptIn, speedAtIn, type Ranges, type SpeedSpan } from './timeline'

/// What to do with one `<audio>` given the video's clock (seconds).
export type SyncAction = { kind: 'none' } | { kind: 'rate'; rate: number } | { kind: 'seek'; to: number }

/// A gap this small is not heard: nothing to do.
const TOLERANCE_S = 0.015
/// Up to this gap, playing, the sound catches up by a change of speed (not
/// heard, unlike a jump); beyond, it jumps. At 3 %, 0,12 s takes 4 s to
/// catch up: a bigger gap is heard too long.
const NUDGE_LIMIT_S = 0.12
/// The change of speed: 3 %, the pitch kept by the browser.
const NUDGE = 0.03
/// How often the sound is checked while playing.
const SYNC_EVERY_MS = 200

/// `video` and `audio` are the clocks of the `<video>` and of one `<audio>`,
/// in seconds. Stopped, any audible gap is closed by a jump at once.
/// `speed` is the speed of the piece played: the nudges go around it.
export function syncAction(video: number, audio: number, playing: boolean, speed = 1): SyncAction {
  const gap = video - audio
  // A micro-second of margin: `10.015 - 10` is a hair above 0.015 in floats.
  if (Math.abs(gap) <= TOLERANCE_S + 1e-6) return { kind: 'none' }
  if (!playing || Math.abs(gap) > NUDGE_LIMIT_S) return { kind: 'seek', to: video }
  return { kind: 'rate', rate: speed * (gap > 0 ? 1 + NUDGE : 1 - NUDGE) }
}

/// One audio track of the clip: its file (`edit` protocol).
export interface PlayerTrack {
  track: GainTrack
  url: string
}

interface Lane {
  element: HTMLAudioElement
  gain: GainNode | null
}

/// `requestVideoFrameCallback` is not in every DOM typing.
type FrameVideo = HTMLVideoElement & {
  requestVideoFrameCallback?: (callback: (now: number, meta: { mediaTime: number }) => void) => number
  cancelVideoFrameCallback?: (handle: number) => void
}

export class Player {
  /// The position under the video, in ms, as the frames show it.
  onTime: ((ms: number) => void) | null = null
  /// Playing started or stopped.
  onPlaying: ((playing: boolean) => void) | null = null
  /// The output chosen in the settings is not there (its name), or is back.
  onOutputMissing: ((name: string | null) => void) | null = null

  #context: AudioContext | null
  #output: Following | null = null
  #lanes = new Map<GainTrack, Lane>()
  #video: FrameVideo | null = null
  #ranges: Ranges = []
  #spans: readonly SpeedSpan[] = []
  /// The speed of the piece under the video (the `<audio>` follow it, the
  /// browser keeping their pitch, as `atempo` does in the export).
  #rate = 1
  #timer: ReturnType<typeof setInterval> | null = null
  #frame: number | null = null
  #detach: (() => void) | null = null
  /// Where to start once the `<video>` is attached, ms.
  #pending: number | null = null

  constructor(tracks: readonly PlayerTrack[]) {
    this.#context = tracks.length > 0 && typeof AudioContext !== 'undefined' ? new AudioContext() : null
    if (this.#context) this.#output = followOutput(this.#context, (name) => this.onOutputMissing?.(name))
    for (const { track, url } of tracks) {
      const element = new Audio()
      // The page and `edit.localhost` are not the same origin: without CORS,
      // Web Audio would only get silence.
      element.crossOrigin = 'anonymous'
      element.preload = 'auto'
      element.src = url
      let gain: GainNode | null = null
      if (this.#context) {
        gain = this.#context.createGain()
        this.#context.createMediaElementSource(element).connect(gain).connect(this.#context.destination)
      }
      this.#lanes.set(track, { element, gain })
    }
  }

  /// The `<video>` of the preview (muted: the sound is the tracks').
  attach(video: HTMLVideoElement): void {
    this.#detach?.()
    const v = video as FrameVideo
    v.muted = true
    this.#video = v
    if (this.#pending !== null) v.currentTime = this.#pending / 1000
    this.#pending = null
    const on = (name: string, handler: () => void) => {
      v.addEventListener(name, handler)
      return () => v.removeEventListener(name, handler)
    }
    const offs = [
      on('playing', () => this.#started()),
      on('pause', () => this.#stopped()),
      on('waiting', () => this.#each((lane) => lane.element.pause())),
      on('ended', () => this.#stopped()),
      on('seeking', () => this.#each((lane) => lane.element.pause())),
      on('seeked', () => {
        this.#speedAt(v.currentTime * 1000)
        this.#align()
        if (!v.paused) this.#playLanes()
        this.onTime?.(v.currentTime * 1000)
      }),
      // Frame callbacks stop when the window is hidden, and do not exist
      // everywhere: the position still moves (4 times a second).
      on('timeupdate', () => this.#at(v.currentTime * 1000)),
    ]
    this.#detach = () => {
      offs.forEach((off) => off())
      this.#stopped()
    }
  }

  /// The kept parts of the clip: the rest is skipped.
  setRanges(ranges: Ranges): void {
    this.#ranges = ranges
  }

  /// The pieces played at another speed than 1.
  setSpeeds(spans: readonly SpeedSpan[]): void {
    this.#spans = spans
    if (this.#video) this.#speedAt(this.#video.currentTime * 1000)
  }

  /// The video and the tracks at the speed of the piece under `ms`.
  #speedAt(ms: number): void {
    const v = this.#video
    const rate = speedAtIn(this.#spans, ms)
    if (!v || (rate === this.#rate && v.playbackRate === rate)) return
    this.#rate = rate
    v.playbackRate = rate
    this.#each(({ element }) => (element.playbackRate = rate))
  }

  /// The gain of a track, at once (a glide of a volume slider).
  setGain(track: GainTrack, value: number): void {
    const lane = this.#lanes.get(track)
    if (lane?.gain) lane.gain.gain.value = Math.min(2, Math.max(0, value))
  }

  setGains(gains: Partial<Record<GainTrack, number>>): void {
    for (const track of this.#lanes.keys()) this.setGain(track, gains[track] ?? 0)
  }

  get playing(): boolean {
    return this.#video !== null && !this.#video.paused
  }

  /// The position, in ms.
  get position(): number {
    return this.#video ? this.#video.currentTime * 1000 : (this.#pending ?? 0)
  }

  /// Starts where the video is, or at the first kept position after it
  /// (at the start once the end is reached).
  async play(): Promise<void> {
    const v = this.#video
    if (!v) return
    void this.#context?.resume()
    const next = nextKeptIn(this.#ranges, v.currentTime * 1000)
    const from = next ?? this.#ranges[0]?.[0]
    if (from !== undefined && Math.abs(from - v.currentTime * 1000) > 1) v.currentTime = from / 1000
    try {
      await v.play()
    } catch {
      // Interrupted by a pause or a new source: nothing to do.
    }
  }

  pause(): void {
    this.#video?.pause()
  }

  toggle(): void {
    if (this.playing) this.pause()
    else void this.play()
  }

  /// Moves to `ms`; before the `<video>` is attached, it starts there.
  seek(ms: number): void {
    const at = Math.max(0, ms)
    if (this.#video) this.#video.currentTime = at / 1000
    else this.#pending = at
    this.onTime?.(at)
  }

  /// Everything stopped and let go (the window loads another clip or
  /// closes).
  destroy(): void {
    this.#detach?.()
    this.#detach = null
    this.#video = null
    this.#each(({ element }) => {
      element.pause()
      element.removeAttribute('src')
      element.load()
    })
    this.#lanes.clear()
    this.#output?.stop()
    this.#output = null
    void this.#context?.close()
    this.#context = null
  }

  #each(action: (lane: Lane) => void): void {
    this.#lanes.forEach(action)
  }

  /// Every track at the video's position, at the speed of the piece.
  #align(): void {
    const v = this.#video
    if (!v) return
    this.#each(({ element }) => {
      element.playbackRate = this.#rate
      if (syncAction(v.currentTime, element.currentTime, false).kind === 'seek') element.currentTime = v.currentTime
    })
  }

  #playLanes(): void {
    this.#each(({ element }) => {
      if (element.paused) void element.play().catch(() => {})
    })
  }

  #started(): void {
    const v = this.#video
    if (!v) return
    this.#align()
    this.#playLanes()
    this.#timer ??= setInterval(() => this.#sync(), SYNC_EVERY_MS)
    if (v.requestVideoFrameCallback && this.#frame === null) {
      this.#frame = v.requestVideoFrameCallback((now, meta) => this.#onFrame(meta.mediaTime))
    }
    this.onPlaying?.(true)
  }

  #stopped(): void {
    if (this.#timer !== null) clearInterval(this.#timer)
    this.#timer = null
    if (this.#frame !== null) this.#video?.cancelVideoFrameCallback?.(this.#frame)
    this.#frame = null
    this.#each(({ element }) => element.pause())
    this.#align()
    this.onPlaying?.(false)
  }

  #sync(): void {
    const v = this.#video
    if (!v || v.paused || v.seeking) return
    this.#each(({ element }) => {
      if (element.paused || element.seeking) return
      const action = syncAction(v.currentTime, element.currentTime, true, this.#rate)
      if (action.kind === 'none') element.playbackRate = this.#rate
      else if (action.kind === 'rate') element.playbackRate = action.rate
      else element.currentTime = action.to
    })
  }

  #onFrame(mediaTime: number): void {
    const v = this.#video
    this.#frame = null
    if (!v) return
    this.#at(mediaTime * 1000)
    if (!v.paused && v.requestVideoFrameCallback) {
      this.#frame = v.requestVideoFrameCallback((now, meta) => this.#onFrame(meta.mediaTime))
    }
  }

  /// A frame at `ms`: skips a removed passage, stops after the last kept part.
  #at(ms: number): void {
    const v = this.#video
    if (!v) return
    this.#speedAt(ms)
    if (!v.paused && this.#ranges.length > 0) {
      const next = nextKeptIn(this.#ranges, ms)
      if (next === null) {
        const end = this.#ranges[this.#ranges.length - 1][1]
        v.pause()
        v.currentTime = end / 1000
        this.onTime?.(end)
        return
      }
      if (next - ms > 1) {
        v.currentTime = next / 1000
        this.onTime?.(next)
        return
      }
    }
    this.onTime?.(ms)
  }
}
