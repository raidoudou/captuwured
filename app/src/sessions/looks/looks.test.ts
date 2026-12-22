import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { speak } from '../../lib/testLanguage'
import type { MediaItem, SessionDetail } from '../../lib/types'
import type { Loaded, PictureTheme } from '../picture'
import { FakeContext } from './fakeCanvas'
import { drawStill, LOOKS, type Look } from './index'
import { density, MAX_MEDIA, spread, timing, turnAt, type Scene } from './story'

const theme: PictureTheme = {
  back: ['#111111'],
  surface: '#222222',
  text: '#eeeeee',
  muted: '#999999',
  tones: ['#0000ff', '#0000cc', '#000099', '#000066'],
  font: 'Segoe UI',
  display: 'Segoe UI Variable Display',
}

const media = (id: number, time: string, kind: 'clip' | 'screenshot' = 'clip', game = 'Hades'): MediaItem =>
  ({ id, kind, taken_at: `2026-12-20 ${time}`, name: `secret-name-${id}.mp4`, path: `C:\\Users\\someone\\${id}`, game }) as MediaItem

function session(over: Partial<SessionDetail> = {}): SessionDetail {
  return {
    id: '2026-12-20 21:00:00',
    start: '2026-12-20 21:00:00',
    end: '2026-12-20 23:47:00',
    seconds: 2 * 3600 + 43 * 60,
    games: ['Hades', 'Celeste'].map((game) => ({ game, icon: null })),
    clips: 8,
    screenshots: 2,
    covers: [],
    stretches: [
      { game: 'Hades', start: '2026-12-20 21:00:00', end: '2026-12-20 22:00:00', recorded: true },
      { game: 'Celeste', start: '2026-12-20 22:30:00', end: '2026-12-20 23:47:00', recorded: true },
    ],
    media: [
      media(1, '21:05:00'),
      media(2, '21:06:00', 'screenshot'),
      media(3, '21:07:00'),
      media(4, '21:50:00'),
      media(5, '22:40:00', 'clip', 'Celeste'),
      media(6, '23:40:00', 'clip', 'Celeste'),
    ],
    copies: [],
    ...over,
  }
}

const image = (width = 1280, height = 720): Loaded => ({ source: { width } as unknown as CanvasImageSource, width, height })

function scene(over: Partial<Scene> & { of?: SessionDetail; count?: number; picture?: Loaded | null } = {}): Scene {
  const { of = session(), count = 6, picture = image(), ...rest } = over
  return {
    session: of,
    shown: of.media.slice(0, count).map((item) => ({ item, image: () => picture })),
    theme,
    pace: 'video',
    width: 1280,
    height: 720,
    ...rest,
  }
}

function painted(look: Look, s: Scene, t: number): FakeContext {
  const g = new FakeContext()
  LOOKS[look](g as unknown as CanvasRenderingContext2D, s, t)
  return g
}

const looks = Object.keys(LOOKS) as Look[]
const end = (s: Scene) => timing(s.shown.length, s.pace).length

afterEach(() => {
  vi.unstubAllGlobals()
  speak('en')
})

describe('the end of the film', () => {
  it('writes its words once the picture has left them room', () => {
    for (const pace of ['video', 'gif'] as const) {
      const s = scene({ pace })
      let said = 0
      for (let t = end(s) - timing(6, pace).outro; t <= end(s); t += 0.02) {
        const { drawn } = painted('film', s, t)
        const pictures = drawn.filter((d) => d.op === 'drawImage' && (d.args[6] as number) < 400)
        const right = Math.max(...pictures.map((d) => (d.args[5] as number) + (d.args[7] as number)))
        const words = drawn.filter((d) => d.op === 'fillText' && d.alpha > 0 && (d.args[1] as number) > 600 && (d.args[2] as number) < 400)
        said += words.length
        for (const word of words) expect(word.args[1] as number).toBeGreaterThan(right)
      }
      expect(said).toBeGreaterThan(0)
    }
  })
})

describe('the timing', () => {
  it('follows the number of media', () => {
    expect(timing(1, 'video').length).toBeCloseTo(5.7)
    expect(timing(6, 'video').length).toBeCloseTo(13.2)
    expect(timing(1, 'gif').length).toBeCloseTo(4)
    expect(timing(6, 'gif').length).toBeCloseTo(6.8)
  })

  it('gives each media its turn', () => {
    const s = scene()
    const { intro, turn, length } = timing(6, 'video')
    expect(turnAt(s, intro - 0.01)).toBeNull()
    expect(turnAt(s, intro)).toEqual({ index: 0, at: 0 })
    expect(turnAt(s, intro + turn)?.index).toBe(1)
    expect(turnAt(s, length)).toBeNull()
  })
})

describe('the density', () => {
  it('is highest where the media are close, and nothing between two games', () => {
    const curve = density(session(), 101)
    expect(curve).toHaveLength(101)
    // 21:06 is at 3.6 %, 23:40 at 95.8 %, 22:15 at 44.9 %.
    expect(curve.indexOf(Math.max(...curve))).toBeLessThan(8)
    expect(Math.max(...curve)).toBeCloseTo(1)
    expect(curve[45]).toBe(0)
    expect(curve[96]).toBeGreaterThan(0.2)
    expect(curve[96]).toBeLessThan(0.9)
  })

  it('is a number for a session of one instant', () => {
    const at = '2026-12-20 21:00:00'
    const one = session({ end: at, stretches: [{ game: 'Hades', start: at, end: at, recorded: false }], media: [media(1, '21:00:00'), media(2, '21:00:00')] })
    expect(density(one, 50).every((v) => v >= 0 && v <= 1)).toBe(true)
  })
})

describe('things put side by side', () => {
  it('stay near their place, inside, without overlap', () => {
    const at = spread([10, 12, 14, 95], 20, 0, 100)
    at.forEach((x, i) => {
      expect(x).toBeGreaterThanOrEqual(10 - 1e-9)
      expect(x).toBeLessThanOrEqual(90 + 1e-9)
      if (i) expect(x - at[i - 1]).toBeGreaterThanOrEqual(20 - 1e-9)
    })
    expect(spread([50], 20, 0, 100)).toEqual([50])
    expect(spread([], 20, 0, 100)).toEqual([])
  })
})

describe.each(looks)('the look %s', (look) => {
  it('draws the same thing for the same time, whatever was drawn before', () => {
    const s = scene()
    const g = new FakeContext()
    const paint = (t: number) => {
      g.drawn = []
      LOOKS[look](g as unknown as CanvasRenderingContext2D, s, t)
      return JSON.stringify(g.drawn)
    }
    const first = paint(4)
    paint(9)
    paint(0)
    expect(paint(4)).toBe(first)
  })

  it('says everything and shows every media at the end', () => {
    speak('fr')
    const of = session()
    const s = scene({ of })
    s.shown.forEach((shown, i) => (shown.image = () => ({ ...image(), source: { i } as unknown as CanvasImageSource })))
    const g = painted(look, s, end(s))
    const said = g.texts.join(' ')
    for (const text of ['Dimanche', 'décembre', '21:00', '23:47', 'Hades', 'Celeste', '2 h 43 min de jeu', '8 clips', '2 captures', 'CaptUwUred']) {
      expect(said).toContain(text)
    }
    const seen = new Set(g.drawn.filter((d) => d.op === 'drawImage').map((d) => (d.args[0] as { i: number }).i))
    expect([...seen].sort()).toEqual([0, 1, 2, 3, 4, 5])
  })

  it('never says a file name nor a folder', () => {
    const s = scene()
    for (let n = 0; n <= 10; n++) {
      expect(painted(look, s, (end(s) * n) / 10).texts.join(' ')).not.toMatch(/secret-name|someone|Users/)
    }
  })

  it('says no time played when it was not recorded', () => {
    const s = scene({ of: session({ seconds: null }) })
    expect(painted(look, s, end(s)).texts.join(' ')).not.toMatch(/played/)
  })

  it('is drawn without media', () => {
    const s = scene({ count: 0 })
    for (const t of [0, 2, end(s)]) expect(painted(look, s, t).drawn.length).toBeGreaterThan(0)
  })

  it('leaves the frame of a media that does not load', () => {
    const s = scene({ count: 2, picture: null })
    const g = painted(look, s, end(s))
    expect(g.drawn.some((d) => d.op === 'drawImage')).toBe(false)
    expect(g.drawn.filter((d) => d.op === 'fill' && d.fill === theme.surface).length).toBeGreaterThanOrEqual(2)
  })

  it.each([
    [3440, 1440],
    [1080, 1920],
    [64, 36],
  ])('never stretches a media of %d × %d', (width, height) => {
    const s = scene({ picture: image(width, height) })
    let count = 0
    for (let n = 0; n <= 12; n++) {
      for (const d of painted(look, s, (end(s) * n) / 12).drawn) {
        if (d.op !== 'drawImage') continue
        const [, sx, sy, sw, sh, , , dw, dh] = d.args as number[]
        count++
        expect(Math.abs(sw / sh / (dw / dh) - 1)).toBeLessThan(0.01)
        expect(sx).toBeGreaterThanOrEqual(-0.01)
        expect(sy).toBeGreaterThanOrEqual(-0.01)
        expect(sx + sw).toBeLessThanOrEqual(width + 0.01)
        expect(sy + sh).toBeLessThanOrEqual(height + 0.01)
      }
    }
    expect(count).toBeGreaterThan(0)
  })

  it('counts the games it does not name', () => {
    const of = session({ games: ['A', 'B', 'C', 'D', 'E'].map((game) => ({ game, icon: null })) })
    const s = scene({ of })
    const { texts } = painted(look, s, end(s))
    expect(texts).toContain('+2')
    expect(texts).not.toContain('D')
  })
})

describe('the image', () => {
  let context: FakeContext
  beforeEach(() => {
    context = new FakeContext()
    vi.stubGlobal(
      'OffscreenCanvas',
      class {
        constructor(
          readonly width: number,
          readonly height: number,
        ) {}
        getContext = () => context
        convertToBlob = async (o: { type: string }) => {
          expect(o.type).toBe('image/png')
          return new Blob([new Uint8Array([this.width / 100, this.height / 100])])
        }
      },
    )
  })

  it.each(looks)('is the end of the story of %s, 1600 × 900', async (look) => {
    const s = scene({ width: 1600, height: 900 })
    expect([...(await drawStill(look, s))]).toEqual([16, 9])
    expect(JSON.stringify(context.drawn)).toBe(JSON.stringify(painted(look, s, end(s)).drawn))
  })

  it('has six media at most', () => {
    expect(MAX_MEDIA).toBe(6)
  })
})