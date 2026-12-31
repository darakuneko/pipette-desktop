// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
// A run's time against a wall clock that is set, and a computer that sleeps.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { useTypingTest } from '../useTypingTest'

/** The wall clock and the monotonic one, moved by hand. */
let wall = 0
let mono = 0

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval', 'setTimeout', 'clearTimeout'] })
  wall = Date.UTC(2026, 0, 1)
  mono = 1000
  vi.spyOn(Date, 'now').mockImplementation(() => wall)
  vi.spyOn(performance, 'now').mockImplementation(() => mono)
})

afterEach(() => {
  vi.restoreAllMocks()
  vi.useRealTimers()
})

function pass(ms: number): void {
  wall += ms
  mono += ms
}

/** `seconds` with the run's update coming every second. */
function tickThrough(seconds: number): void {
  for (let i = 0; i < seconds; i++) {
    pass(1000)
    act(() => { vi.advanceTimersByTime(1000) })
  }
}

/** A sleep: the wall clock goes on, the monotonic one only on some systems.
 *  The last number is what a key pressed right after it adds to the run. */
const SLEEPS: [string, (ms: number) => void, number][] = [
  ['the monotonic clock stops', (ms) => { wall += ms }, 0],
  ['the monotonic clock goes on', pass, 1000],
]

/** A run of one word, its first letter typed. `finish` types the rest. */
function startWordRun() {
  const { result } = renderHook(() => useTypingTest({ mode: 'words', wordCount: 1, punctuation: false, numbers: false }, 'english'))
  const word = result.current.state.words[0]
  const type = (key: string): void => { act(() => result.current.processKeyEvent(key, false, false, false)) }
  type(word[0])
  const finish = (): number => {
    for (const ch of word.slice(1)) type(ch)
    expect(result.current.state.status).toBe('finished')
    return result.current.state.endTime! - result.current.state.startTime!
  }
  return { result, finish }
}

describe('useTypingTest — the clock of a run', () => {
  it('is not changed by setting the wall clock back', () => {
    const { result, finish } = startWordRun()

    wall -= 3_600_000
    tickThrough(10)

    expect(finish()).toBe(10_000)
    expect(result.current.wpm).toBe(Math.round(result.current.state.correctChars / 5 / (10 / 60)))
  })

  it('ends a time run at its limit however late the tick comes', () => {
    const { result } = renderHook(() => useTypingTest({ mode: 'time', duration: 15, punctuation: false, numbers: false }, 'english'))
    act(() => result.current.processKeyEvent(result.current.state.words[0][0], false, false, false))

    pass(3_600_000)
    act(() => { vi.advanceTimersByTime(1000) })

    expect(result.current.state.status).toBe('finished')
    expect(result.current.state.endTime! - result.current.state.startTime!).toBe(15_000)
    expect(result.current.elapsedSeconds).toBe(15)
  })
})

describe('useTypingTest — a gap in the updates of a run without a time limit', () => {
  it.each(SLEEPS)('is taken out when found by the next update, as %s', (_name, sleep) => {
    const { result, finish } = startWordRun()
    tickThrough(3)

    sleep(600_000)
    tickThrough(1)

    expect(finish()).toBe(4000)
    expect(result.current.state.gapped).toBe(true)
  })

  it.each(SLEEPS)('is taken out when a key comes before the next update, as %s', (_name, sleep, left) => {
    const { result, finish } = startWordRun()
    tickThrough(3)

    sleep(600_000)

    expect(finish()).toBe(3000 + left)
    expect(result.current.state.gapped).toBe(true)
  })

  it('counts a gap shorter than 5 seconds', () => {
    const { result, finish } = startWordRun()
    tickThrough(3)

    pass(4999)

    expect(finish()).toBe(7999)
    expect(result.current.state.gapped).toBeUndefined()
  })

  // A window in the background whose timers come once a second.
  it('counts time without typing while the updates still come', () => {
    const { finish } = startWordRun()
    tickThrough(30)
    expect(finish()).toBe(30_000)
  })

  // A window in the background whose timers come once a minute.
  it('takes out the minutes between updates that come a minute apart', () => {
    const { finish } = startWordRun()
    tickThrough(3)

    for (let i = 0; i < 3; i++) {
      pass(60_000)
      act(() => { vi.advanceTimersByTime(1000) })
    }

    expect(finish()).toBe(6000)
  })

  it('is left in a time run, which ends at its limit', () => {
    const { result } = renderHook(() => useTypingTest({ mode: 'time', duration: 60, punctuation: false, numbers: false }, 'english'))
    act(() => result.current.processKeyEvent(result.current.state.words[0][0], false, false, false))
    tickThrough(3)

    pass(20_000)
    act(() => result.current.processKeyEvent('x', false, false, false))
    tickThrough(40)

    expect(result.current.state.status).toBe('finished')
    expect(result.current.state.endTime! - result.current.state.startTime!).toBe(60_000)
    expect(result.current.state.gapped).toBeUndefined()
  })
})

describe('useTypingTest — the wall clock set during a run', () => {
  it.each([
    ['forward', 3_600_000],
    ['back', -3_600_000],
  ])('does not end a time run, or change its time, set %s', (_name, by) => {
    const { result } = renderHook(() => useTypingTest({ mode: 'time', duration: 60, punctuation: false, numbers: false }, 'english'))
    act(() => result.current.processKeyEvent(result.current.state.words[0][0], false, false, false))
    tickThrough(3)

    wall += by
    tickThrough(1)

    expect(result.current.state.status).toBe('running')
    expect(result.current.elapsedSeconds).toBe(4)
    expect(result.current.remainingSeconds).toBe(56)
    // The keystroke log is timed on the wall clock.
    expect(result.current.state.gapped).toBe(true)
  })

  it('does not change the time of a run without a time limit', () => {
    const { finish } = startWordRun()
    wall += 3_600_000
    tickThrough(10)
    expect(finish()).toBe(10_000)
  })
})
