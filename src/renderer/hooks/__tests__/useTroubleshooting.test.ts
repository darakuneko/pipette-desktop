// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
//
// importLocalData's cancelled/error outcomes must be distinguished by the
// renderer — a cancelled file picker leaves whatever result was already
// displayed alone, while a failure both flips the result to 'error' and
// stores the raw main-process message for display.

import { describe, it, expect, vi, beforeEach } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { useTroubleshooting } from '../useTroubleshooting'

const mockImportLocalData = vi.fn()
const mockExportLocalData = vi.fn()

beforeEach(() => {
  vi.clearAllMocks()
  window.vialAPI = {
    ...(window.vialAPI ?? {}),
    importLocalData: mockImportLocalData,
    exportLocalData: mockExportLocalData,
  } as unknown as typeof window.vialAPI
})

describe('useTroubleshooting — importLocalData outcomes', () => {
  it('sets importOutcome to success on a plain success', async () => {
    mockImportLocalData.mockResolvedValue({ success: true })
    const { result } = renderHook(() => useTroubleshooting())

    await act(async () => {
      await result.current.handleImport()
    })

    expect(result.current.importOutcome).toEqual({ status: 'success' })
  })

  it('leaves a prior outcome untouched when the file picker is cancelled', async () => {
    mockImportLocalData.mockResolvedValueOnce({ success: false, error: 'boom' })
    const { result } = renderHook(() => useTroubleshooting())

    await act(async () => {
      await result.current.handleImport()
    })
    expect(result.current.importOutcome).toEqual({ status: 'error', message: 'boom' })

    mockImportLocalData.mockResolvedValueOnce({ success: true, cancelled: true })
    await act(async () => {
      await result.current.handleImport()
    })

    // Cancelling a second import attempt must not clear the previous
    // failure's displayed outcome.
    expect(result.current.importOutcome).toEqual({ status: 'error', message: 'boom' })
  })

  it('sets importOutcome to error and stores the raw message on failure', async () => {
    mockImportLocalData.mockResolvedValue({ success: false, error: 'Corrupted index: /tmp/foo' })
    const { result } = renderHook(() => useTroubleshooting())

    await act(async () => {
      await result.current.handleImport()
    })

    expect(result.current.importOutcome).toEqual({ status: 'error', message: 'Corrupted index: /tmp/foo' })
  })

  it('clears busy after import settles', async () => {
    mockImportLocalData.mockResolvedValue({ success: true })
    const { result } = renderHook(() => useTroubleshooting())

    await act(async () => {
      await result.current.handleImport()
    })

    expect(result.current.busy).toBe(false)
  })
})

describe('useTroubleshooting — exportLocalData outcomes', () => {
  async function run(result: { current: ReturnType<typeof useTroubleshooting> }, what: 'handleExport' | 'handleImport') {
    await act(async () => {
      await result.current[what]()
    })
  }

  it('stores the raw message when the export fails', async () => {
    mockExportLocalData.mockResolvedValue({ success: false, error: 'disk full' })
    const { result } = renderHook(() => useTroubleshooting())

    await run(result, 'handleExport')

    expect(result.current.exportError).toBe('disk full')
  })

  it('clears the message with the next export that succeeds', async () => {
    mockExportLocalData.mockResolvedValueOnce({ success: false, error: 'disk full' })
    mockExportLocalData.mockResolvedValueOnce({ success: true })
    const { result } = renderHook(() => useTroubleshooting())

    await run(result, 'handleExport')
    await run(result, 'handleExport')

    expect(result.current.exportError).toBeNull()
  })

  it('gives way to the outcome of a later import, but not to a cancelled one', async () => {
    mockExportLocalData.mockResolvedValue({ success: false, error: 'disk full' })
    mockImportLocalData.mockResolvedValueOnce({ success: true, cancelled: true })
    mockImportLocalData.mockResolvedValueOnce({ success: true })
    const { result } = renderHook(() => useTroubleshooting())

    await run(result, 'handleExport')
    await run(result, 'handleImport')
    expect(result.current.exportError).toBe('disk full')

    await run(result, 'handleImport')
    expect(result.current.exportError).toBeNull()
    expect(result.current.importOutcome).toEqual({ status: 'success' })
  })
})
