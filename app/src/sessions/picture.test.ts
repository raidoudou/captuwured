import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { speak } from '../lib/testLanguage'
import type { MediaItem, SessionDetail } from '../lib/types'
import { drawPicture, frames, PICTURE, proposed, toggled, type PictureTheme } from './picture'

/// A 2D context that records what is drawn; a text is as wide as half its
/// font size a character.
class FakeContext {
  font = '10px sans-serif'
  fillStyle = '#000000'
  globalAlpha = 1
  textAlign = 'start'
  textBaseline = 'alphabetic'
  drawn: { op: string; args: unknown[]; fill: string }[] = []

  measureText(text: string): { width: number } {
    const px = Number(/([\d.]+)px/.exec(this.font)![1])
    return { width: text.length * px * 0.5 }
  }
  private record(op: string, args: unknown[]): void {
    this.drawn.push({ op, args, fill: this.fillStyle })
  }
  fillText = (...args: unknown[]) => this.record('fillText', args)
  drawImage = (...args: unknown[]) => this.record('drawImage', args)
  fillRect = (...args: unknown[]) => this.record('fillRect', args)
  roundRect = (...args: unknown[]) => this.record('roundRect', args)
  arc = (...args: unknown[]) => this.record('arc', args)
  fill = () => this.record('fill', [])
  clip = () => this.record('clip', [])
  beginPath = () => {}
  save = () => {}
  restore = () => {}
}

let context: FakeContext

class FakeCanvas {
  constructor(
    readonly width: number,
    readonly height: number,
  ) {}
  getContext(): FakeContext {
    return context
  }
  async convertToBlob(options?: { type?: string }): Promise<Blob> {
    expect(options?.type).toBe('image/png')
    return new Blob([new Uint8Array([this.width / 100, this.height / 100])], { type: 'image/png' })
  }
}

const theme: PictureTheme = {
  back: ['#111111'],
  surface: '#222222',
  text: '#eeeeee',
  muted: '#999999',
  tones: ['#0000ff', '#0000cc', '#000099', '#000066'],
  font: 'Segoe UI',
  display: 'Segoe UI Variable Display',
}

const media = (id: number, kind: 'clip' | 'screenshot' = 'clip'): MediaItem =>
  ({ id, kind, taken_at: `2026-12-20 21:${String(id).padStart(2, '0')}:00`, name: `secret-name-${id}.mp4`, path: `C:\\Users\\someone\\${id}`, game: 'Hades' }) as MediaItem

function session(games = ['Hades', 'Celeste'], seconds: number | null = 2 * 3600 + 43 * 60): SessionDetail {
  const items = Array.from({ length: 10 }, (_, n) => media(n + 1, n % 5 === 0 ? 'screenshot' : 'clip'))
  return {
    id: '2026-12-20 21:00:00',
    start: '2026-12-20 21:00:00',
    end: '2026-12-20 23:47:00',
    seconds,
    games: games.map((game) => ({ game, icon: null })),
    clips: 8,
    screenshots: 2,
    covers: [],
    stretches: games.map((game) => ({ game, start: '2026-12-20 21:00:00', end: '2026-12-20 23:47:00', recorded: true })),
    media: items,
    copies: [],
  }
}

const image = { source: {} as CanvasImageSource, width: 960, height: 540 }
const texts = () => context.drawn.filter((d) => d.op === 'fillText').map((d) => String(d.args[0]))

beforeEach(() => {
  context = new FakeContext()
  vi.stubGlobal('OffscreenCanvas', FakeCanvas)
})
afterEach(() => {
  vi.unstubAllGlobals()
  speak('en')
})

describe('the frames of the picture', () => {
  it('are as many as the pictures, inside, and do not overlap', () => {
    for (const count of [0, 1, 2, 3, 4] as const) {
      const list = frames(count)
      expect(list).toHaveLength(count)
      list.forEach((a, i) => {
        expect(a.x).toBeGreaterThanOrEqual(0)
        expect(a.y).toBeGreaterThanOrEqual(0)
        expect(a.x + a.w).toBeLessThanOrEqual(PICTURE.width)
        expect(a.y + a.h).toBeLessThanOrEqual(PICTURE.height)
        for (const b of list.slice(i + 1)) {
          expect(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y).toBe(true)
        }
      })
    }
  })
})

describe('the pictures proposed', () => {
  it('are spread over the evening', () => {
    const ten = Array.from({ length: 10 }, (_, n) => media(n))
    expect(proposed(ten)).toEqual([0, 3, 6, 9])
    expect(proposed(ten.slice(0, 2))).toEqual([0, 1])
    expect(proposed([])).toEqual([])
  })

  it('a fifth is refused, one chosen can be taken out', () => {
    expect(toggled([1, 2, 3], 4)).toEqual([1, 2, 3, 4])
    expect(toggled([1, 2, 3, 4], 5)).toBeNull()
    expect(toggled([1, 2, 3, 4], 2)).toEqual([1, 3, 4])
  })
})

describe('the picture', () => {
  it('says the day, the games, the time and the counts, and no file name', async () => {
    speak('fr')
    const bytes = await drawPicture(session(), [1, 4], theme, async () => image)
    expect([...bytes]).toEqual([16, 9])
    const said = texts().join(' ')
    expect(said).toContain('Dimanche')
    expect(said).toContain('décembre')
    for (const text of ['Hades', 'Celeste', '2 h 43 min de jeu', '8 clips', '2 captures', '21:00', '23:47', 'CaptUwUred']) {
      expect(said).toContain(text)
    }
    expect(said).not.toMatch(/secret-name|someone|Users/)
    expect(context.drawn.filter((d) => d.op === 'drawImage')).toHaveLength(2)
  })

  it('writes no duration when the time was not recorded', async () => {
    await drawPicture(session(['Hades'], null), [], theme, async () => image)
    expect(texts().join(' ')).not.toMatch(/played/)
  })

  it('cuts a long list of games', async () => {
    await drawPicture(session(['A', 'B', 'C', 'D', 'E']), [], theme, async () => image)
    expect(texts()).toContain('+2')
    expect(texts()).not.toContain('D')
  })

  it('keeps every text inside its column', async () => {
    const long = 'A game with a name that never ends, the definitive edition of the year'
    await drawPicture(session([long]), [1], theme, async () => image)
    const shown = texts().find((text) => text.startsWith('A game'))!
    expect(shown.endsWith('…')).toBe(true)
  })

  it('a picture that does not load leaves its frame, the rest is drawn', async () => {
    await drawPicture(session(), [1, 4], theme, async (item) => (item.id === 1 ? null : image))
    expect(context.drawn.filter((d) => d.op === 'drawImage')).toHaveLength(1)
    expect(context.drawn.filter((d) => d.op === 'fill' && d.fill === theme.surface)).toHaveLength(2)
    expect(texts()).toContain('CaptUwUred')
  })
})
