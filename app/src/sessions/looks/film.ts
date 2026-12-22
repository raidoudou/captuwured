import { gameLabel } from '../../games/tiles'
import { formatTime } from '../../lib/format'
import type { Context } from '../picture'
import { dayText, timesText } from '../sessions'
import { box, clamp, ease, ending, gameNames, lines, mix, numbers, picture, pop, signature, since, stage, timing, toneOf, turnAt, WIDE, write, type Scene } from './story'

// Film: the media fill the frame one after the other while a film strip
// fills below; at the end the last one makes room for the numbers.

/// The film itself: the back of the theme, darker.
export const filmOf = (back: string): string => `color-mix(in srgb, ${back} 45%, #000)`
const STRIP = { x: 48, y: 414, w: 904, h: 104 }
const TOP = 40
const TALL = 352

export function paint(g: Context, scene: Scene, t: number): void {
  stage(g, scene, () => {
    const { session, theme, shown } = scene
    const { intro, turn } = timing(shown.length, scene.pace)
    const end = ending(scene, t)
    const frame = { x: 48, y: TOP, w: mix(904, 560, end), h: TALL }
    const now = turnAt(scene, t)
    const index = now?.index ?? (t < intro ? -1 : shown.length - 1)

    if (index >= 0) {
      const arrived = ease(since(scene, index, t) / (turn * 0.15))
      if (index > 0 && arrived < 1) picture(g, scene, index - 1, t, frame, 12)
      g.globalAlpha = arrived
      picture(g, scene, index, t, frame, 12)
      g.globalAlpha = 1
      if (end < 1) {
        const { item } = shown[index]
        const said = `${gameLabel(item.game)} · ${formatTime(item.taken_at)}`
        g.globalAlpha = arrived * (1 - end)
        g.font = `600 17px ${theme.font}`
        const width = Math.min(520, g.measureText(said).width)
        box(g, { x: 64, y: 344, w: width + 32, h: 34 }, 17, 'rgba(0, 0, 0, .62)')
        write(g, scene, said, 80, 367, { size: 17, colour: '#ffffff', weight: 600, width })
        g.globalAlpha = 1
      }
    }

    // The day: alone at first, then beside the last media.
    const gone = shown.length ? 1 - clamp((t - intro + 0.15) / 0.3) : 1 - end
    if (gone > 0) {
      const come = ease(t / Math.min(0.9, intro * 0.75))
      g.globalAlpha = gone * come
      write(g, scene, dayText(session), WIDE / 2, mix(236, 210, come), { size: 56, colour: theme.text, weight: 700, align: 'center', width: 904, font: theme.display })
      write(g, scene, timesText(session), WIDE / 2, 254, { size: 26, colour: theme.muted, align: 'center' })
      g.globalAlpha = 1
    }
    // Not before the picture has left them their room.
    const told = clamp((end - 0.9) / (1 - 0.9))
    if (told > 0) {
      g.globalAlpha = told
      const x = mix(690, 640, end)
      const width = 952 - 640
      g.font = `700 40px ${theme.display}`
      let y = TOP + 36
      for (const line of lines(g, dayText(session), width)) {
        write(g, scene, line, x, y, { size: 40, colour: theme.text, weight: 700, width, font: theme.display })
        y += 44
      }
      write(g, scene, timesText(session), x, y - 10, { size: 18, colour: theme.muted, width })
      y += 40
      numbers(session, told).forEach((text, i) => {
        write(g, scene, text, x, y, { size: i ? 24 : 28, colour: i ? theme.text : theme.tones[0], weight: 700, width })
        y += 36
      })
      const names = gameNames(scene)
      y = TOP + TALL - (names.length - 1) * 24 - 6
      for (const { name, tone } of names) {
        if (tone) box(g, { x, y: y - 12, w: 12, h: 12 }, 3, tone)
        write(g, scene, name, x + 20, y, { size: 16, colour: theme.text, width: width - 20 })
        y += 24
      }
      g.globalAlpha = 1
    }

    strip(g, scene, t)
    signature(g, scene, 548)
  })
}

/// The film strip, with the media seen so far.
function strip(g: Context, scene: Scene, t: number): void {
  const { theme, shown } = scene
  const main = theme.back[theme.back.length - 1]
  box(g, STRIP, 8, filmOf(main))
  for (let x = STRIP.x + 10; x < STRIP.x + STRIP.w - 14; x += 16) {
    box(g, { x, y: STRIP.y + 5, w: 8, h: 6 }, 2, main)
    box(g, { x, y: STRIP.y + STRIP.h - 11, w: 8, h: 6 }, 2, main)
  }
  const h = STRIP.h - 32
  const cell = (h * 16) / 9
  const gap = 12
  const left = STRIP.x + (STRIP.w - shown.length * (cell + gap) + gap) / 2
  shown.forEach(({ item }, i) => {
    const age = since(scene, i, t)
    const size = pop(age / 0.35)
    if (age < 0 || size <= 0) return
    const x = left + i * (cell + gap)
    const w = cell * size
    picture(g, scene, i, t, { x: x + (cell - w) / 2, y: STRIP.y + 16 + (h - h * size) / 2, w, h: h * size }, 4)
    g.fillStyle = toneOf(scene, item.game)
    g.fillRect(x, STRIP.y + 16 + h - 3, cell * clamp(size), 3)
  })
}