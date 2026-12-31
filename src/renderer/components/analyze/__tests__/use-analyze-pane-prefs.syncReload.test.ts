// @vitest-environment jsdom
// SPDX-License-Identifier: GPL-2.0-or-later
// The Analyze pane follows the keyboard it shows (`selectedUid`), which can
// differ from the connected one, when a sync merge rewrote its settings.

import { describe, it, expect, vi, beforeEach } from 'vitest'
import { act, renderHook, waitFor } from '@testing-library/react'
import type { PipetteSettings, TypingTestResult } from '../../../../shared/types/pipette-settings'
import { useAnalyzePanePrefs } from '../use-analyze-pane-prefs'
import { dispatchSyncUnitApplied } from '../../../hooks/use-sync-unit-applied'

const RESULT: TypingTestResult = {
  date: '2026-01-01T00:00:00.000Z', wpm: 80, accuracy: 99, wordCount: 50,
  correctChars: 400, incorrectChars: 4, durationSeconds: 60,
}

function settings(analyze: PipetteSettings['analyze'], typingTestResults: TypingTestResult[] = []): PipetteSettings {
  return { _rev: 1, keyboardLayout: 'qwerty', autoAdvance: true, layerNames: [], analyze, typingTestResults }
}

const getSpy = vi.fn<(uid: string) => Promise<PipetteSettings | null>>()
const patchSpy = vi.fn<(uid: string, partial: Partial<PipetteSettings>) => Promise<{ success: true }>>()

beforeEach(() => {
  getSpy.mockReset()
  patchSpy.mockReset().mockResolvedValue({ success: true })
  Object.defineProperty(window, 'vialAPI', {
    value: {
      pipetteSettingsGet: (uid: string) => getSpy(uid),
      pipetteSettingsPatch: (uid: string, partial: Partial<PipetteSettings>) => patchSpy(uid, partial),
    },
    writable: true,
    configurable: true,
  })
})

describe('useAnalyzePanePrefs sync reload', () => {
  it('re-reads the selected keyboard silently and ignores the connected one', async () => {
    getSpy.mockResolvedValueOnce(settings({ fingerAssignments: { '0,0': 'left-pinky' }, showBenchmark: true }))
    const { result } = renderHook(() => useAnalyzePanePrefs('selected'))
    await waitFor(() => expect(result.current.fingersLoading).toBe(false))
    expect(result.current.fingerAssignments).toEqual({ '0,0': 'left-pinky' })

    act(() => { dispatchSyncUnitApplied('keyboards/connected/settings') })
    expect(getSpy).toHaveBeenCalledTimes(1)

    const loadingStates: boolean[] = []
    getSpy.mockImplementationOnce(async () => {
      loadingStates.push(result.current.fingersLoading)
      return settings({ fingerAssignments: { '0,0': 'right-index' }, showBenchmark: false }, [RESULT])
    })
    act(() => { dispatchSyncUnitApplied('keyboards/selected/settings') })
    await waitFor(() => expect(result.current.showBenchmark).toBe(false))
    expect(getSpy).toHaveBeenLastCalledWith('selected')
    expect(result.current.fingerAssignments).toEqual({ '0,0': 'right-index' })
    expect(result.current.typingTestResults).toHaveLength(1)
    expect(loadingStates).toEqual([false])
    expect(result.current.fingersLoading).toBe(false)
  })

  it('keeps a just-saved toggle when a reload started before the save', async () => {
    getSpy.mockResolvedValueOnce(settings({ showBenchmark: true }))
    const { result } = renderHook(() => useAnalyzePanePrefs('kb'))
    await waitFor(() => expect(result.current.fingersLoading).toBe(false))

    let resolveStale!: (prefs: PipetteSettings) => void
    getSpy.mockReturnValueOnce(new Promise((res) => { resolveStale = res }))
    act(() => { dispatchSyncUnitApplied('keyboards/kb/settings') })
    getSpy.mockResolvedValueOnce(settings({ showBenchmark: false }))
    await act(async () => { await result.current.handleShowBenchmarkChange(false) })
    await act(async () => { resolveStale(settings({ showBenchmark: true })) })
    await waitFor(() => expect(getSpy).toHaveBeenCalledTimes(3))
    expect(result.current.showBenchmark).toBe(false)
  })

  it('keeps the result identity when a reload changed none of its fields', async () => {
    getSpy.mockResolvedValue(settings({ fingerAssignments: { '0,0': 'left-pinky' } }, [RESULT]))
    const { result } = renderHook(() => useAnalyzePanePrefs('kb'))
    await waitFor(() => expect(result.current.typingTestResults).toHaveLength(1))
    const { fingerAssignments, typingTestResults } = result.current

    act(() => { dispatchSyncUnitApplied('keyboards/kb/settings') })
    await waitFor(() => expect(getSpy).toHaveBeenCalledTimes(2))
    await act(async () => { await Promise.resolve() })
    expect(result.current.fingerAssignments).toBe(fingerAssignments)
    expect(result.current.typingTestResults).toBe(typingTestResults)
  })
})

describe('useAnalyzePanePrefs with settings that cannot be read', () => {
  const STORED = settings({ fingerAssignments: { '0,0': 'left-pinky' }, showBenchmark: true }, [RESULT])

  async function renderUnread(failures: number) {
    for (let i = 0; i < failures; i++) getSpy.mockRejectedValueOnce(new Error('unreadable'))
    getSpy.mockResolvedValue(STORED)
    const rendered = renderHook(() => useAnalyzePanePrefs('kb'))
    await waitFor(() => expect(rendered.result.current.fingersLoading).toBe(false))
    return rendered
  }

  // The fingers shown are not the stored ones: they are read again before a
  // save, and the change goes on top.
  it('saves nothing while they cannot be read, then adds to the stored fingers', async () => {
    const { result } = await renderUnread(2)
    await act(async () => { await result.current.handleFingerAssignmentsSave({ '0,1': 'left-ring' }) })
    expect(patchSpy).not.toHaveBeenCalled()

    await act(async () => { await result.current.handleShowBenchmarkChange(false) })
    const fingers = { '0,0': 'left-pinky', '0,1': 'left-ring' }
    expect(patchSpy).toHaveBeenCalledExactlyOnceWith('kb', { analyze: { fingerAssignments: fingers, showBenchmark: false } })
    expect(result.current.fingerAssignments).toEqual(fingers)
    expect(result.current.showBenchmark).toBe(false)
    expect(result.current.typingTestResults).toHaveLength(1)
  })

  it('saves the changes on top when a sync merge brings the file', async () => {
    const { result } = await renderUnread(2)
    await act(async () => { await result.current.handleFingerAssignmentsSave({ '0,1': 'left-ring' }) })
    await act(async () => { dispatchSyncUnitApplied('keyboards/kb/settings') })

    await waitFor(() => expect(patchSpy).toHaveBeenCalledOnce())
    expect(patchSpy.mock.calls[0][1]).toEqual({
      analyze: { fingerAssignments: { '0,0': 'left-pinky', '0,1': 'left-ring' } },
    })
  })

  it('keeps what was not saved while another keyboard is shown', async () => {
    let failures = 2
    getSpy.mockImplementation(async (uid) => {
      if (uid === 'kb' && failures-- > 0) throw new Error('unreadable')
      return STORED
    })
    const { result, rerender } = renderHook(({ uid }) => useAnalyzePanePrefs(uid), { initialProps: { uid: 'kb' } })
    await waitFor(() => expect(result.current.fingersLoading).toBe(false))
    await act(async () => { await result.current.handleFingerAssignmentsSave({ '0,1': 'left-ring' }) })
    await act(async () => { rerender({ uid: 'other' }) })
    await act(async () => { rerender({ uid: 'kb' }) })

    const fingers = { '0,0': 'left-pinky', '0,1': 'left-ring' }
    await waitFor(() => expect(result.current.fingerAssignments).toEqual(fingers))
    expect(patchSpy).toHaveBeenCalledExactlyOnceWith('kb', { analyze: { fingerAssignments: fingers } })
  })

  it('saves to its keyboard a read that ends after another one is shown', async () => {
    getSpy.mockRejectedValueOnce(new Error('unreadable'))
    const { result, rerender } = renderHook(({ uid }) => useAnalyzePanePrefs(uid), { initialProps: { uid: 'kb' } })
    await waitFor(() => expect(result.current.fingersLoading).toBe(false))
    let release!: () => void
    getSpy.mockImplementationOnce(() => new Promise((resolve) => { release = () => resolve(STORED) }))
    let saving!: Promise<void>
    act(() => { saving = result.current.handleFingerAssignmentsSave({ '0,1': 'left-ring' }) })
    getSpy.mockResolvedValueOnce(settings({ fingerAssignments: { '1,1': 'right-ring' } }))
    await act(async () => { rerender({ uid: 'other' }) })
    await act(async () => { release(); await saving })

    expect(patchSpy).toHaveBeenCalledExactlyOnceWith('kb', {
      analyze: { fingerAssignments: { '0,0': 'left-pinky', '0,1': 'left-ring' } },
    })
    expect(result.current.fingerAssignments).toEqual({ '1,1': 'right-ring' })
  })
})
