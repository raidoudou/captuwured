import { describe, expect, it } from 'vitest'

import { LeaveQueue } from './leaving'

describe('leaving the editor page', () => {
  it('a page shown again waits for the leave of the one before', async () => {
    const queue = new LeaveQueue()
    const log: string[] = []
    let release!: () => void
    queue.leave(async () => {
      await new Promise<void>((resolve) => (release = resolve))
      log.push('left')
    })
    const shown = queue.settled().then(() => log.push('pending asked'))
    await Promise.resolve()
    expect(log).toEqual([])
    release()
    await shown
    expect(log).toEqual(['left', 'pending asked'])
  })

  it('a failed leave does not block the next page', async () => {
    const queue = new LeaveQueue()
    queue.leave(() => Promise.reject(new Error('core gone')))
    await expect(queue.settled()).resolves.toBeUndefined()
  })
})
