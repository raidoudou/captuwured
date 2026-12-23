import { describe, expect, it } from 'vitest'

import { thumbUrl } from '../lib/api'
import type { MediaItem } from '../lib/types'
import { aboutToEdit, openedAs } from './opening'

const item = (id: number, kind: MediaItem['kind']) => ({ id, kind, mtime_ms: 7 }) as MediaItem

describe('what the editor knows while it opens', () => {
  it('nothing before the library asked', () => {
    expect(openedAs(null)).toBeNull()
    expect(openedAs(1)).toBeNull()
  })

  it('the picture and the kind of the media asked, not of another', () => {
    aboutToEdit(item(1, 'clip'))
    aboutToEdit(item(2, 'screenshot'))
    expect(openedAs(2)).toMatchObject({ kind: 'screenshot' })
    expect(openedAs(2)?.picture).toBe(thumbUrl(item(2, 'screenshot')))
    expect(openedAs(1)).toBeNull()
  })
})
