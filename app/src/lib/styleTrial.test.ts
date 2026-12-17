import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { startTrial, TRIAL_SECONDS } from './styleTrial'

describe('style trial', () => {
  beforeEach(() => vi.useFakeTimers())
  afterEach(() => vi.useRealTimers())

  const run = () => {
    const apply = vi.fn()
    const onEnd = vi.fn()
    const trial = startTrial({ previous: 'windows11', next: 'addon:style-x', apply, onEnd, now: () => Date.now() })
    return { apply, onEnd, trial }
  }

  it('applies next at once', () => {
    const { apply, trial } = run()
    expect(apply).toHaveBeenCalledWith('addon:style-x')
    expect(trial.secondsLeft()).toBe(TRIAL_SECONDS)
  })

  it('goes back after 15 s', () => {
    const { apply, onEnd, trial } = run()
    vi.advanceTimersByTime(14_000)
    expect(trial.secondsLeft()).toBe(1)
    expect(onEnd).not.toHaveBeenCalled()
    vi.advanceTimersByTime(1_000)
    expect(apply).toHaveBeenLastCalledWith('windows11')
    expect(onEnd).toHaveBeenCalledWith(false)
  })

  it('keep stops the countdown', () => {
    const { apply, onEnd, trial } = run()
    trial.keep()
    expect(onEnd).toHaveBeenCalledWith(true)
    vi.advanceTimersByTime(20_000)
    expect(apply).toHaveBeenCalledTimes(1)
    expect(onEnd).toHaveBeenCalledTimes(1)
  })

  it('go back restores previous', () => {
    const { apply, onEnd, trial } = run()
    trial.goBack()
    expect(apply).toHaveBeenLastCalledWith('windows11')
    expect(onEnd).toHaveBeenCalledWith(false)
    vi.advanceTimersByTime(20_000)
    expect(onEnd).toHaveBeenCalledTimes(1)
  })

  it('dispose clears the timer', () => {
    const { apply, onEnd, trial } = run()
    trial.dispose()
    vi.advanceTimersByTime(20_000)
    expect(apply).toHaveBeenCalledTimes(1)
    expect(onEnd).not.toHaveBeenCalled()
  })
})
