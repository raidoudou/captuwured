// What the shared evening is made from: the media chosen, and the theme.

import type { MediaItem } from '../lib/types'
import { MAX_MEDIA } from './looks/story'

export const PICTURE = { width: 1600, height: 900 } as const

/// The colours and fonts of the theme, resolved (`readTheme`).
export type PictureTheme = {
  /// Painted one over the other.
  back: string[]
  surface: string
  text: string
  muted: string
  /// Of the games, as in the timeline of the page.
  tones: string[]
  font: string
  display: string
}

/// An image a canvas can draw, with its size.
export type Loaded = { source: CanvasImageSource; width: number; height: number }

export type Context = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D

/// The media proposed: up to six, spread over the evening.
export function proposed(media: MediaItem[]): number[] {
  const count = Math.min(MAX_MEDIA, media.length)
  return Array.from({ length: count }, (_, i) => media[Math.floor((i * (media.length - 1)) / Math.max(1, count - 1))].id)
}

/// `ids` with `id` put in or taken out; `null`: there are six already.
export function toggled(ids: number[], id: number): number[] | null {
  if (ids.includes(id)) return ids.filter((other) => other !== id)
  return ids.length < MAX_MEDIA ? [...ids, id] : null
}

/// The theme in use, read from the page.
export function readTheme(): PictureTheme {
  const style = getComputedStyle(document.documentElement)
  const token = (name: string) => style.getPropertyValue(name).trim()
  const [accent, text, main, dim] = [token('--acc'), token('--tx'), token('--main'), token('--dim')]
  const display = document.querySelector('.display')
  return {
    back: [token('--mica'), main],
    surface: token('--sub'),
    text,
    muted: token('--mut'),
    // Those of SessionTimeline.
    tones: [
      accent,
      `color-mix(in srgb, ${accent} 45%, ${text})`,
      `color-mix(in srgb, ${accent} 50%, ${main})`,
      `color-mix(in srgb, ${accent} 25%, ${dim})`,
    ],
    font: getComputedStyle(document.body).fontFamily,
    display: getComputedStyle(display ?? document.body).fontFamily,
  }
}