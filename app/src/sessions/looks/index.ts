import type { Context } from '../picture'
import { paint as film } from './film'
import { paint as polaroids } from './polaroids'
import { paint as skyline } from './skyline'
import { timing, type Scene } from './story'

/// `config.sessions.look`.
export type Look = 'film' | 'skyline' | 'polaroids'

/// In the order they are proposed.
export const LOOK_NAMES: readonly Look[] = ['film', 'skyline', 'polaroids']

/// Draws a scene at `t` seconds: the same picture each time for the same
/// `t`.
export const LOOKS: Record<Look, (g: Context, scene: Scene, t: number) => void> = { film, skyline, polaroids }

/// The image: the end of the story, as a PNG.
export async function drawStill(look: Look, scene: Scene): Promise<Uint8Array> {
  const canvas = new OffscreenCanvas(scene.width, scene.height)
  const g = canvas.getContext('2d')
  if (!g) throw new Error('no 2D canvas')
  LOOKS[look](g, scene, timing(scene.shown.length, scene.pace).length)
  const blob = await canvas.convertToBlob({ type: 'image/png' })
  return new Uint8Array(await blob.arrayBuffer())
}