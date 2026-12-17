// The style contract (`addons/STYLES.md`) against the components: every
// part a component names is documented and every documented part exists;
// no look stays outside the cascade layers (an unlayered rule beats every
// layer, so a style could not change it); no colour in the style files
// (colours are the theme's).

import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join, relative } from 'node:path'

import { describe, expect, it } from 'vitest'

const SRC = join(__dirname, '..')
const STYLES_DOC = join(SRC, '..', '..', 'addons', 'STYLES.md')

function files(dir: string, ext: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name)
    if (statSync(path).isDirectory()) return files(path, ext)
    return path.endsWith(ext) ? [path] : []
  })
}

const components = files(SRC, '.svelte')
const name = (path: string) => relative(SRC, path).replaceAll('\\', '/')

/// The parts the components name, by part, with where.
function usedParts(): Map<string, string[]> {
  const used = new Map<string, string[]>()
  for (const file of components) {
    for (const found of readFileSync(file, 'utf8').matchAll(/data-part="([^"]*)"/g)) {
      used.set(found[1], [...(used.get(found[1]) ?? []), name(file)])
    }
  }
  return used
}

/// The parts of the table of `STYLES.md`: rows `| \`name\` | … |`.
function documentedParts(): string[] {
  const doc = readFileSync(STYLES_DOC, 'utf8')
  return [...doc.slice(doc.indexOf('\n## Parts')).matchAll(/^\| `([a-z0-9-]+)` \|/gm)].map((m) => m[1])
}

/// What a `<style>` block holds outside `@layer base` / `@layer windows11`
/// at its top level (comments aside): unlayered rules.
export function unlayered(css: string): string[] {
  const text = css.replace(/\/\*[\s\S]*?\*\//g, '')
  const out: string[] = []
  let depth = 0
  let start = 0
  for (let i = 0; i < text.length; i++) {
    const c = text[i]
    if (c === '{') {
      if (depth === 0) {
        const prelude = text.slice(start, i).trim()
        if (!/^@layer (base|windows11)$/.test(prelude)) out.push(prelude)
      }
      depth++
    } else if (c === '}') {
      depth--
      if (depth === 0) start = i + 1
    } else if (c === ';' && depth === 0) {
      const statement = text.slice(start, i).trim()
      if (statement) out.push(statement)
      start = i + 1
    }
  }
  const rest = text.slice(start).trim()
  if (rest) out.push(rest)
  return out
}

const NAMED_COLOURS =
  /(?<![\w-])(red|green|blue|black|white|gray|grey|yellow|orange|purple|pink|silver|maroon|navy|teal|olive|lime|aqua|fuchsia|brown|gold|cyan|magenta)(?![\w-])/

describe('the style contract', () => {
  it('every data-part is documented', () => {
    const documented = new Set(documentedParts())
    const missing = [...usedParts()].filter(([part]) => !documented.has(part)).map(([p, where]) => `${p} (${where})`)
    expect(missing).toEqual([])
  })

  it('every documented part exists', () => {
    const used = usedParts()
    expect(documentedParts().filter((part) => !used.has(part))).toEqual([])
  })

  it('parts are written as plain names', () => {
    const dynamic = components.filter((file) => /data-part=\{/.test(readFileSync(file, 'utf8'))).map(name)
    expect(dynamic).toEqual([])
    const bad = [...usedParts().keys()].filter((part) => !/^[a-z][a-z0-9-]*$/.test(part))
    expect(bad).toEqual([])
  })

  it('no svelte file keeps a rule outside the layers', () => {
    const found: string[] = []
    for (const file of components) {
      const style = /<style[^>]*>([\s\S]*?)<\/style>/.exec(readFileSync(file, 'utf8'))
      if (!style) continue
      for (const rule of unlayered(style[1])) found.push(`${name(file)}: ${rule}`)
    }
    expect(found).toEqual([])
  })

  it('the check of the layers finds an unlayered rule', () => {
    expect(unlayered('/* x */ @layer windows11 { .a { b: c } } @layer base { .d {} }')).toEqual([])
    expect(unlayered('@layer windows11 { .a {} } .b { c: d } @keyframes k { to {} }')).toEqual(['.b', '@keyframes k'])
    expect(unlayered('@layer style { .a {} }')).toEqual(['@layer style'])
  })

  it('no colour literal in app/src/styles', () => {
    const found: string[] = []
    for (const file of files(join(SRC, 'styles'), '.css')) {
      const text = readFileSync(file, 'utf8').replace(/\/\*[\s\S]*?\*\//g, '')
      text.split('\n').forEach((line, i) => {
        if (/#[0-9a-fA-F]{3,8}\b/.test(line) || /rgba?\(\s*\d/.test(line) || NAMED_COLOURS.test(line)) {
          found.push(`${name(file)}:${i + 1}: ${line.trim()}`)
        }
      })
    }
    expect(found).toEqual([])
  })
})
