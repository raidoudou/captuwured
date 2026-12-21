import { describe, expect, it } from 'vitest'

import { imageExportOf, trackImageExport } from './imageExports'

/// A promise settled from outside.
function pending<T>(): { work: Promise<T>; resolve: (value: T) => void; reject: (error: unknown) => void } {
  let resolve!: (value: T) => void
  let reject!: (error: unknown) => void
  const work = new Promise<T>((res, rej) => {
    resolve = res
    reject = rej
  })
  return { work, resolve, reject }
}

describe('the exports of screenshots going on', () => {
  it('an export is found by its media until it ends', async () => {
    expect(imageExportOf(7)).toBeUndefined()
    const { work, resolve } = pending<string>()
    expect(trackImageExport(7, work)).toBe(work)
    expect(imageExportOf(7)).toBe(work)
    // Another media has none.
    expect(imageExportOf(8)).toBeUndefined()
    resolve('copy.png')
    await expect(imageExportOf<string>(7)).resolves.toBe('copy.png')
    await Promise.resolve()
    expect(imageExportOf(7)).toBeUndefined()
  })

  it('a failed export is forgotten too, and its failure is the caller’s', async () => {
    const { work, reject } = pending<string>()
    const tracked = trackImageExport(9, work)
    reject(new Error('disk full'))
    await expect(tracked).rejects.toThrow('disk full')
    await Promise.resolve()
    expect(imageExportOf(9)).toBeUndefined()
  })

  it('the end of an earlier export leaves a later one of the same media', async () => {
    const first = pending<string>()
    const second = pending<string>()
    trackImageExport(3, first.work)
    trackImageExport(3, second.work)
    first.resolve('a.png')
    await first.work
    await Promise.resolve()
    expect(imageExportOf(3)).toBe(second.work)
    second.resolve('b.png')
    await second.work
    await Promise.resolve()
    expect(imageExportOf(3)).toBeUndefined()
  })
})
