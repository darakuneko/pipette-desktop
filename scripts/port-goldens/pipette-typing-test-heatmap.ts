// SPDX-License-Identifier: GPL-2.0-or-later
// Records the typing view heatmap hook over a series of polls. Used by
// pipette-typing-test-runs.ts.

import { act, cleanup, renderHook } from '@testing-library/react'
import { vi } from 'vitest'
import { useTypingHeatmap } from '../../src/renderer/typing-test/useTypingHeatmap'
import type { TypingHeatmapCell } from '../../src/shared/types/typing-analytics'

const WINDOW_MS = 60_000
const POLL_MS = 5_000

type Heat = Record<string, TypingHeatmapCell>

/** Reads with keys that grow, shrink, vanish and come back. */
function reads(): Heat[] {
  const cell = (total: number, tap = 0, hold = 0): TypingHeatmapCell => ({ total, tap, hold })
  const fixed: Heat[] = [
    { '0,0': cell(3), '0,1': cell(5, 4, 1), '1,1': cell(0) },
    { '0,0': cell(4), '0,1': cell(5, 4, 1) },
    { '0,0': cell(4), '0,1': cell(9, 6, 3), '2,3': cell(1) },
    { '0,0': cell(2) },
    { '0,0': cell(2), '0,1': cell(2, 1, 1) },
    {},
    {},
  ]
  const tail = Array.from({ length: 20 }, (_, i): Heat => (i < 8 ? { '0,0': cell(2 + i), '3,3': cell(i * i, i, 0) } : { '0,0': cell(9) }))
  return [...fixed, ...tail]
}

export async function recordHeatmap(): Promise<unknown> {
  vi.useFakeTimers()
  vi.setSystemTime(Date.UTC(2025, 5, 1))
  const data = reads()
  const sent: { heat: Heat; now: number }[] = []
  let next = 0
  window.vialAPI = {
    typingAnalyticsGetMatrixHeatmap: vi.fn(async () => {
      const heat = data[next++] ?? {}
      sent.push({ heat, now: Date.now() })
      return heat
    }),
  } as unknown as typeof window.vialAPI
  const hook = renderHook(() => useTypingHeatmap({ uid: 'kb', layer: 0, enabled: true, pollIntervalMs: POLL_MS, windowMs: WINDOW_MS }))
  const results: unknown[] = []
  const capture = (): void => {
    const r = hook.result.current
    results.push({
      cells: r.cells ? [...r.cells] : null, maxTotal: r.maxTotal, maxTap: r.maxTap, maxHold: r.maxHold,
    })
  }
  await act(async () => {})
  capture()
  for (let i = 1; i < data.length; i++) {
    await act(async () => { await vi.advanceTimersByTimeAsync(POLL_MS) })
    capture()
  }
  hook.unmount()
  cleanup()
  vi.useRealTimers()
  return { windowMs: WINDOW_MS, reads: sent, results }
}
