import { gameLabel } from '../../games/tiles'
import { formatTime } from '../../lib/format'
import type { Context } from '../picture'
import { dayText, timesText } from '../sessions'
import { box, clamp, ease, ending, HIGH, legend, mix, numbers, picture, signature, since, stage, timing, WIDE, write, type Scene } from './story'

// Polaroids: photos fall on the table one by one, each with its time.

/// The white of the paper and its ink: the one thing the theme does not
/// colour.
export const PAPER = '#fbf6ee'
const INK = '#4a3b36'
const FAINT = '#80695f'

const BAND = 470

/// Where the photos land for 1 to 6 of them: `[x, y, degrees]` of their
/// centre, and their size.
const TABLE: { size: number; at: [number, number, number][] }[] = [
  { size: 1.9, at: [[500, 240, -3]] },
  { size: 1.55, at: [[285, 225, -5], [715, 245, 4]] },
  { size: 1.25, at: [[190, 205, -6], [505, 275, 3], [812, 200, 6]] },
  { size: 1.08, at: [[275, 135, -5], [690, 128, 4], [335, 350, 4], [752, 345, -5]] },
  { size: 1.05, at: [[170, 140, -6], [500, 128, 3], [828, 150, 6], [330, 352, 5], [672, 350, -4]] },
  { size: 1.05, at: [[165, 138, -6], [498, 126, 3], [832, 148, 6], [172, 356, 5], [505, 350, -3], [836, 358, -6]] },
]

export function paint(g: Context, scene: Scene, t: number): void {
  stage(g, scene, () => {
    const { session, theme, shown } = scene
    const { intro } = timing(shown.length, scene.pace)
    const end = ending(scene, t)
    const table = TABLE[Math.max(0, Math.min(TABLE.length, shown.length) - 1)]

    shown.slice(0, TABLE.length).forEach(({ item }, i) => {
      const fall = since(scene, i, t) / 0.5
      if (fall <= 0) return
      const landed = ease(fall)
      const [x, y, angle] = table.at[i]
      const size = table.size * mix(1.6, 1, landed)
      g.save()
      g.globalAlpha = clamp(fall * 2.5)
      g.translate(x, mix(y - 120, y, landed))
      g.rotate(((angle + mix(14, 0, landed)) * Math.PI) / 180)
      g.scale(size, size)
      box(g, { x: -113, y: -83, w: 232, h: 182 }, 5, 'rgba(0, 0, 0, .3)')
      box(g, { x: -118, y: -90, w: 236, h: 184 }, 5, PAPER)
      picture(g, scene, i, t, { x: -107, y: -79, w: 214, h: 134 }, 2)
      const time = write(g, scene, formatTime(item.taken_at), -105, 81, { size: 17, colour: INK, weight: 600 })
      write(g, scene, gameLabel(item.game), 105, 81, { size: 14, colour: FAINT, align: 'right', width: 198 - time })
      g.restore()
    })

    const come = ease(t / Math.min(0.9, intro))
    g.globalAlpha = 0.95
    g.fillStyle = theme.back[theme.back.length - 1]
    g.fillRect(0, BAND, WIDE, HIGH - BAND + 1)
    g.globalAlpha = come
    write(g, scene, dayText(session), 40, 512, { size: 32, colour: theme.text, weight: 700, width: 480, font: theme.display })
    const times = write(g, scene, timesText(session), 40, 541, { size: 17, colour: theme.muted })
    legend(g, scene, 40 + times + 24, 541, 15, 760 - times)
    g.globalAlpha = end
    let right = 952
    const said = numbers(session, end)
    for (let i = said.length - 1; i >= 0; i--) {
      right -= write(g, scene, said[i], right, 512, { size: 20, colour: i ? theme.text : theme.tones[0], weight: 700, align: 'right' }) + 20
    }
    g.globalAlpha = 1
    signature(g, scene, 541)
  })
}