import { describe, expect, it, vi } from 'vitest'

import { revealRadius, revealTheme } from './themeReveal'

describe('the reveal of a theme', () => {
  it('covers the window to its farthest corner', () => {
    expect(revealRadius(0, 0, 300, 400)).toBe(500)
    expect(revealRadius(300, 400, 300, 400)).toBe(500)
    expect(revealRadius(150, 200, 300, 400)).toBe(250)
  })

  it('changes the theme at once without View Transitions', () => {
    const add = vi.fn()
    vi.stubGlobal('document', { documentElement: { classList: { add, remove: vi.fn() } } })
    try {
      const change = vi.fn()
      revealTheme(change, null)
      expect(change).toHaveBeenCalledOnce()
      expect(add).not.toHaveBeenCalled()
    } finally {
      vi.unstubAllGlobals()
    }
  })
})
