// The motion of the app (`windows11/motion.css`): on parts that exist, for
// who wants motion only, and without ever laying the page out again.

import { readFileSync } from 'node:fs'
import { join } from 'node:path'

import { describe, expect, it } from 'vitest'

import { AT_ONCE, arrive } from '../library/arrive'

const css = readFileSync(join(__dirname, 'windows11', 'motion.css'), 'utf8')
  .replaceAll('\r\n', '\n')
  .replace(/\/\*[\s\S]*?\*\//g, '')
const doc = readFileSync(join(__dirname, '..', '..', '..', 'addons', 'STYLES.md'), 'utf8')

describe('motion.css', () => {
  it('names only parts of the contract', () => {
    const parts = new Set([...css.matchAll(/data-part="([^"]+)"/g)].map((m) => m[1]))
    expect(parts.size).toBeGreaterThan(20)
    expect([...parts].filter((part) => !doc.includes(`| \`${part}\` |`))).toEqual([])
  })

  it('moves nothing for who asked for no motion', () => {
    const open = css.indexOf('{', css.indexOf('@media (prefers-reduced-motion: no-preference)'))
    let depth = 0
    let end = open
    do depth += css[end] === '{' ? 1 : css[end] === '}' ? -1 : 0
    while (depth > 0 && ++end)
    const outside = css.slice(0, open) + css.slice(end)
    expect(outside.match(/(^|\s)(animation|transition)\s*:/)).toBeNull()
  })

  it('animates only what costs no layout', () => {
    const frames = css.slice(css.indexOf('@keyframes'))
    const props = new Set([...frames.matchAll(/^\s+([a-z-]+):/gm)].map((m) => m[1]))
    expect([...props].sort()).toEqual(['opacity', 'rotate', 'scale', 'translate'])
  })

  it('has the frames of every animation it names', () => {
    const named = new Set([...css.matchAll(/animation: ([a-z-]+)/g)].map((m) => m[1]))
    const defined = new Set([...css.matchAll(/@keyframes ([a-z-]+)/g)].map((m) => m[1]))
    expect([...named].sort()).toEqual([...defined].sort())
  })
})

describe('arrive', () => {
  it('stays still where nothing animates', () => {
    expect(arrive({} as Element)().duration).toBe(0)
  })

  it('moves a few cards, not a whole list', async () => {
    await Promise.resolve()
    const node = { animate() {} } as unknown as Element
    const before = globalThis.matchMedia
    globalThis.matchMedia = (() => ({ matches: false })) as unknown as typeof matchMedia
    try {
      const many = Array.from({ length: AT_ONCE + 1 }, () => arrive(node))
      await Promise.resolve()
      const few = Array.from({ length: AT_ONCE }, () => arrive(node))
      await Promise.resolve()
      expect(many.every((card) => card().duration === 0)).toBe(true)
      expect(few.every((card) => card().duration! > 0)).toBe(true)
    } finally {
      globalThis.matchMedia = before
    }
  })
})
