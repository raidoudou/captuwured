import type { Context } from '../picture'
import { endsOf, titleOf, underOf } from '../period'
import { bars, place } from '../sessions'
import { box, clamp, density, ease, ending, legend, mix, numbers, picture, pop, signature, since, spread, stage, timing, toneOf, write, type Scene } from './story'

// Skyline: a curve draws itself in the colours of the games, higher where
// more was captured; the media pop up over it as it reaches them.

const LEFT = 48
const WIDTH = 904
const FLOOR = 496
const TALL = 172
const STEPS = 301
/// Bottom of the pictures.
const UNDER = 298

/// How far the curve is at `t`, in % of the evening: at the place of each
/// media when its turn starts.
function reached(scene: Scene, t: number): number {
  const { intro, turn, outro, length } = timing(scene.shown.length, scene.pace)
  const stops: [number, number][] = [
    [intro * 0.5, 0],
    ...scene.shown.map(({ item }, i): [number, number] => [intro + i * turn, place(scene.session, item.taken_at)]),
    [length - outro * 0.7, 100],
  ]
  if (t <= stops[0][0]) return 0
  for (let i = 1; i < stops.length; i++) {
    const [[from, a], [to, b]] = [stops[i - 1], stops[i]]
    if (t < to) return mix(a, b, clamp((t - from) / (to - from)))
  }
  return 100
}

export function paint(g: Context, scene: Scene, t: number): void {
  stage(g, scene, () => {
    const { session, theme, shown } = scene
    const { intro } = timing(shown.length, scene.pace)
    const come = ease(t / Math.min(0.9, intro))
    const end = ending(scene, t)
    const head = reached(scene, t)
    const curve = density(session, STEPS)
    const x = (percent: number) => LEFT + (percent / 100) * WIDTH
    const y = (percent: number) => {
      const at = (percent / 100) * (STEPS - 1)
      const [a, b] = [curve[Math.floor(at)], curve[Math.ceil(at)]]
      // At the edge of a gap the curve stops, it does not go down.
      return FLOOR - TALL * (a && b ? mix(a, b, at % 1) : Math.max(a, b))
    }

    g.globalAlpha = come
    write(g, scene, titleOf(session), LEFT, mix(92, 80, come), { size: 44, colour: theme.text, weight: 700, width: 620, font: theme.display })
    write(g, scene, underOf(session), LEFT, 110, { size: 20, colour: theme.muted })
    legend(g, scene, LEFT, 142, 17, 620)
    g.globalAlpha = end
    numbers(session, end).forEach((text, i) =>
      write(g, scene, text, 952, 72 + i * 34, { size: i ? 23 : 30, colour: i ? theme.text : theme.tones[0], weight: 700, align: 'right', width: 300 }),
    )
    g.globalAlpha = 1

    for (const bar of bars(session)) {
      const to = Math.min(bar.left + bar.width, head)
      if (to <= bar.left && !(head >= 100)) continue
      hill(g, bar.left, Math.max(to, bar.left + 0.4), theme.tones[bar.tone], bar.recorded ? 1 : 0.6, x, y)
    }
    // Those of a period are too many, and not all here.
    for (const item of session.period ? [] : session.media) {
      const at = place(session, item.taken_at)
      if (at > head) continue
      g.fillStyle = theme.text
      if (item.kind === 'screenshot') box(g, { x: x(at) - 4, y: y(at) - 4, w: 8, h: 8 }, 2, theme.text)
      else {
        g.beginPath()
        g.arc(x(at), y(at), 4, 0, 2 * Math.PI)
        g.fill()
      }
    }

    const w = Math.min(240, (WIDTH + 10) / Math.max(1, shown.length) - 10)
    const h = (w * 9) / 16
    const places = shown.map(({ item }) => place(session, item.taken_at))
    const centres = spread(places.map(x), w + 10, LEFT - 5, LEFT + WIDTH + 5)
    shown.forEach(({ item }, i) => {
      const age = since(scene, i, t)
      const size = pop(age / 0.4)
      if (age < 0 || size <= 0) return
      const tone = toneOf(scene, item.game)
      g.strokeStyle = tone
      g.lineWidth = 2
      g.beginPath()
      g.moveTo(x(places[i]), y(places[i]) - 5)
      g.lineTo(centres[i], UNDER)
      g.stroke()
      const frame = (extra: number) => ({
        x: centres[i] - (w * size) / 2 - extra,
        y: UNDER - h / 2 - (h * size) / 2 - extra,
        w: w * size + 2 * extra,
        h: h * size + 2 * extra,
      })
      box(g, frame(3), 10, tone)
      picture(g, scene, i, t, frame(0), 8)
    })

    if (head > 0 && head < 100) {
      g.strokeStyle = theme.text
      g.lineWidth = 2
      g.beginPath()
      g.moveTo(x(head), UNDER + 8)
      g.lineTo(x(head), FLOOR + 4)
      g.stroke()
    }
    const [first, last] = endsOf(session)
    write(g, scene, first, LEFT, 520, { size: 16, colour: theme.muted })
    write(g, scene, last, 952, 520, { size: 16, colour: theme.muted, align: 'right' })
    signature(g, scene, 548)
  })
}

/// The curve from `from` to `to` (in %), filled.
function hill(g: Context, from: number, to: number, tone: string, alpha: number, x: (at: number) => number, y: (at: number) => number): void {
  const steps = Math.max(2, Math.ceil((to - from) * 3))
  const at = Array.from({ length: steps + 1 }, (_, i) => Math.min(100, mix(from, to, i / steps)))
  const fill = g.createLinearGradient(0, FLOOR - TALL, 0, FLOOR)
  fill.addColorStop(0, tone)
  fill.addColorStop(1, `color-mix(in srgb, ${tone} 15%, transparent)`)
  g.globalAlpha = alpha
  g.beginPath()
  g.moveTo(x(at[0]), FLOOR)
  for (const p of at) g.lineTo(x(p), y(p))
  g.lineTo(x(at[steps]), FLOOR)
  g.closePath()
  g.fillStyle = fill
  g.fill()
  g.beginPath()
  g.moveTo(x(at[0]), y(at[0]))
  for (const p of at) g.lineTo(x(p), y(p))
  g.strokeStyle = tone
  g.lineWidth = 3
  g.stroke()
  g.globalAlpha = 1
}