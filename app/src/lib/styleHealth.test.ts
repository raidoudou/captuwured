import { describe, expect, it } from 'vitest'

import { ESSENTIAL_PARTS, healthFailures, type PartProbe } from './styleHealth'

const sound = (part: string): PartProbe => ({
  part,
  found: true,
  width: 40,
  height: 20,
  inView: true,
  visible: true,
  hitsItself: true,
})

describe('style health', () => {
  it('healthFailures passes a sound frame', () => {
    expect(healthFailures(ESSENTIAL_PARTS.map(sound))).toEqual([])
  })

  it('healthFailures lists a hidden nav', () => {
    expect(healthFailures([{ ...sound('nav'), visible: false }, sound('nav-settings')])).toEqual(['nav'])
  })

  it('healthFailures lists an off-screen settings entry', () => {
    expect(healthFailures([sound('nav'), { ...sound('nav-settings'), inView: false }])).toEqual(['nav-settings'])
  })

  it('healthFailures lists a covered window-controls', () => {
    expect(healthFailures([{ ...sound('window-controls'), hitsItself: false }])).toEqual(['window-controls'])
  })

  it('healthFailures lists a missing or empty part', () => {
    expect(
      healthFailures([
        { ...sound('nav'), found: false },
        { ...sound('nav-settings'), width: 0 },
      ]),
    ).toEqual(['nav', 'nav-settings'])
  })
})
