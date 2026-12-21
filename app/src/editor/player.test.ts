import { afterEach, describe, expect, it, vi } from 'vitest'

import { Player, syncAction } from './player'

describe('syncAction', () => {
  it('leaves a gap of at most 15 ms alone', () => {
    expect(syncAction(10, 10, true)).toEqual({ kind: 'none' })
    expect(syncAction(10.015, 10, true)).toEqual({ kind: 'none' })
    expect(syncAction(10, 10.01, true)).toEqual({ kind: 'none' })
    expect(syncAction(10, 10.01, false)).toEqual({ kind: 'none' })
  })

  it('speeds up a sound that lags behind the image', () => {
    expect(syncAction(10.1, 10, true)).toEqual({ kind: 'rate', rate: 1.03 })
  })

  it('slows down a sound ahead of the image', () => {
    expect(syncAction(10, 10.1, true)).toEqual({ kind: 'rate', rate: 0.97 })
  })

  it('nudges around the speed of the piece played', () => {
    expect(syncAction(10.1, 10, true, 2)).toEqual({ kind: 'rate', rate: 2.06 })
    expect(syncAction(10, 10.1, true, 0.5)).toEqual({ kind: 'rate', rate: 0.485 })
  })

  it('jumps when the gap is too large', () => {
    expect(syncAction(10.3, 10, true)).toEqual({ kind: 'seek', to: 10.3 })
    expect(syncAction(10, 10.3, true)).toEqual({ kind: 'seek', to: 10 })
    // Beyond 0,12 s a change of speed would take too long.
    expect(syncAction(10.15, 10, true)).toEqual({ kind: 'seek', to: 10.15 })
  })

  it('jumps at once when stopped', () => {
    expect(syncAction(10.02, 10, false)).toEqual({ kind: 'seek', to: 10.02 })
    expect(syncAction(10, 10.1, false)).toEqual({ kind: 'seek', to: 10 })
  })
})

describe('the speed of the pieces', () => {
  /// What the player uses of a `<video>` or an `<audio>`.
  class FakeMedia {
    currentTime = 0
    playbackRate = 1
    muted = false
    paused = true
    crossOrigin = ''
    preload = ''
    src = ''
    readyState = 4
    handlers = new Map<string, () => void>()
    addEventListener(name: string, handler: () => void): void {
      this.handlers.set(name, handler)
    }
    removeEventListener(name: string): void {
      this.handlers.delete(name)
    }
    pause(): void {
      this.paused = true
    }
    play(): Promise<void> {
      this.paused = false
      return Promise.resolve()
    }
  }

  afterEach(() => vi.unstubAllGlobals())

  /// A player of two tracks on a fake video; `sounds`: their `<audio>`.
  function player(): { p: Player; video: FakeMedia; sounds: FakeMedia[] } {
    const sounds: FakeMedia[] = []
    vi.stubGlobal(
      'Audio',
      class extends FakeMedia {
        constructor() {
          super()
          sounds.push(this)
        }
      },
    )
    const p = new Player([
      { track: 'mix', url: 'mix.m4a' },
      { track: 'game', url: 'game.m4a' },
    ] as ConstructorParameters<typeof Player>[0])
    const video = new FakeMedia()
    p.attach(video as unknown as HTMLVideoElement)
    return { p, video, sounds }
  }

  const rates = (video: FakeMedia, sounds: FakeMedia[]) => [video.playbackRate, ...sounds.map((s) => s.playbackRate)]

  it('the video and every track take the speed of the piece under the video', () => {
    const { p, video, sounds } = player()
    expect(sounds).toHaveLength(2)
    video.currentTime = 3
    p.setSpeeds([
      { from: 2_000, to: 4_000, speed: 2 },
      { from: 6_000, to: 8_000, speed: 0.5 },
    ])
    expect(rates(video, sounds)).toEqual([2, 2, 2])
    // The video moved to another piece: the speed follows when it gets there.
    video.currentTime = 7
    video.handlers.get('seeked')?.()
    expect(rates(video, sounds)).toEqual([0.5, 0.5, 0.5])
    // Outside every piece with a speed: 1.
    video.currentTime = 5
    video.handlers.get('seeked')?.()
    expect(rates(video, sounds)).toEqual([1, 1, 1])
  })

  it('new speeds apply at once where the video is, and none is 1', () => {
    const { p, video, sounds } = player()
    video.currentTime = 1
    p.setSpeeds([{ from: 0, to: 2_000, speed: 4 }])
    expect(rates(video, sounds)).toEqual([4, 4, 4])
    // The end of a piece is not in it.
    p.setSpeeds([{ from: 0, to: 1_000, speed: 4 }])
    expect(rates(video, sounds)).toEqual([1, 1, 1])
    p.setSpeeds([{ from: 0, to: 2_000, speed: 0.25 }])
    expect(rates(video, sounds)).toEqual([0.25, 0.25, 0.25])
    p.setSpeeds([])
    expect(rates(video, sounds)).toEqual([1, 1, 1])
  })

  it('speeds set before the video is attached wait for it', () => {
    const sounds: FakeMedia[] = []
    vi.stubGlobal(
      'Audio',
      class extends FakeMedia {
        constructor() {
          super()
          sounds.push(this)
        }
      },
    )
    const p = new Player([{ track: 'mix', url: 'mix.m4a' }] as ConstructorParameters<typeof Player>[0])
    p.setSpeeds([{ from: 0, to: 2_000, speed: 2 }])
    expect(sounds[0].playbackRate).toBe(1)
    const video = new FakeMedia()
    p.attach(video as unknown as HTMLVideoElement)
    video.handlers.get('seeked')?.()
    expect(rates(video, sounds)).toEqual([2, 2])
  })
})