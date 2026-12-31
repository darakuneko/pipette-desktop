// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
//
// Focused coverage for the analyze save panel's "overwrite same name"
// flow over an in-memory filter store: a fresh entry takes the old one's
// place in one store call, so a failed overwrite keeps the old condition,
// and the Hub link stays with it.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { clearMocks } from '@tauri-apps/api/mocks'
import { useAnalyzeFilterStore } from '../useAnalyzeFilterStore'
import type { AnalyzeFilterSnapshotPayload } from '../useAnalyzeFilterStore'
import type { AnalyzeFilterSnapshotMeta } from '../../../shared/types/analyze-filter-store'
import { analyzeFilterBackends } from './analyze-filter-backends'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}))

const PAYLOAD: AnalyzeFilterSnapshotPayload = {
  version: 1,
  analysisTab: 'summary',
  range: { fromMs: 0, toMs: 86_400_000 },
  filters: {
    deviceScopes: ['own'],
    appScopes: [],
    heatmap: {},
    wpm: {},
    interval: {},
    activity: { calendar: {} },
    layer: {},
    ergonomics: {},
    bigrams: {},
    layoutComparison: { targetLayoutId: null },
  } as unknown as AnalyzeFilterSnapshotPayload['filters'],
}

const OLD_ENTRY: AnalyzeFilterSnapshotMeta = {
  id: 'old-id',
  label: 'My Filter',
  filename: 'old.json',
  savedAt: '2026-01-01T00:00:00.000Z',
}

const NEW_ENTRY: AnalyzeFilterSnapshotMeta = {
  id: 'new-id',
  label: 'My Filter',
  filename: 'new.json',
  savedAt: '2026-05-04T00:00:00.000Z',
}

let stored: AnalyzeFilterSnapshotMeta[] = []

const mockList = vi.fn()
const mockSave = vi.fn()
const mockReplace = vi.fn()
const mockDelete = vi.fn()
const mockSetHubPostId = vi.fn()

const backends = analyzeFilterBackends(
  {
    analyzeFilterStoreList: mockList,
    analyzeFilterStoreSave: mockSave,
    analyzeFilterStoreReplace: mockReplace,
    analyzeFilterStoreDelete: mockDelete,
    analyzeFilterStoreSetHubPostId: mockSetHubPostId,
  },
  { syncOnUnitApplied: () => () => {} },
)

beforeEach(() => {
  vi.clearAllMocks()
  stored = [OLD_ENTRY]
  mockList.mockImplementation(async () => ({ success: true, entries: stored }))
  mockSave.mockImplementation(async () => {
    stored = [NEW_ENTRY, ...stored]
    return { success: true, entry: NEW_ENTRY }
  })
  // As the store does: the new entry takes the link of the one it replaces.
  mockReplace.mockImplementation(async (_uid, oldId: string) => {
    const old = stored.find((e) => e.id === oldId)
    const entry = { ...NEW_ENTRY, hubPostId: old?.hubPostId, hubPrivate: old?.hubPrivate }
    stored = [entry, ...stored.filter((e) => e.id !== oldId)]
    return { success: true, entry }
  })
  mockDelete.mockImplementation(async (_uid, id: string) => {
    stored = stored.filter((e) => e.id !== id)
    return { success: true }
  })
  mockSetHubPostId.mockResolvedValue({ success: true })
})

afterEach(() => {
  clearMocks()
})

describe.each(backends)('useAnalyzeFilterStore.overwriteSnapshot ($name)', (backend) => {
  beforeEach(() => {
    backend.install()
  })

  async function renderOverwrite() {
    const rendered = renderHook(() => useAnalyzeFilterStore({ uid: 'kb-1' }))
    await act(async () => { await rendered.result.current.refreshEntries() })
    const overwrite = async (): Promise<string | null> => {
      let returned: string | null = 'sentinel'
      await act(async () => {
        returned = await rendered.result.current.overwriteSnapshot('old-id', 'My Filter', PAYLOAD, 'cond summary')
      })
      return returned
    }
    return { ...rendered, overwrite }
  }

  it('swaps the entries in one store call, with the new summary', async () => {
    const { result, overwrite } = await renderOverwrite()

    expect(await overwrite()).toBe('new-id')
    expect(mockReplace).toHaveBeenCalledWith(
      'kb-1',
      'old-id',
      JSON.stringify(PAYLOAD, null, 2),
      'My Filter',
      'cond summary',
    )
    expect(mockDelete).not.toHaveBeenCalled()
    expect(mockSave).not.toHaveBeenCalled()
    expect(result.current.entries.map((e) => e.id)).toEqual(['new-id'])
    expect(result.current.error).toBeNull()
    expect(result.current.saving).toBe(false)
  })

  it.each([
    { link: 'public', fields: { hubPostId: 'post-xyz' } },
    { link: 'private', fields: { hubPrivate: { id: 'p1', url: '/u', expiresAt: null } } },
  ])('keeps the $link Hub link without a further call', async ({ fields }) => {
    stored = [{ ...OLD_ENTRY, ...fields }]
    const { result, overwrite } = await renderOverwrite()

    await overwrite()

    expect(result.current.entries).toEqual([expect.objectContaining({ id: 'new-id', ...fields })])
    expect(mockSetHubPostId).not.toHaveBeenCalled()
  })

  const failed = 'analyzeFilterStore.saveFailed'
  const full = 'analyzeFilterStore.maxEntriesReached'
  it.each([
    { name: 'is refused', key: failed, fail: () => Promise.resolve({ success: false, error: 'IO error' }) },
    { name: 'is full', key: full, fail: () => Promise.resolve({ success: false, error: 'max entries reached' }) },
    { name: 'rejects', key: failed, fail: () => Promise.reject(new Error('no space left')) },
  ])('keeps the old condition and shows the error when the store call $name', async ({ key, fail }) => {
    mockSave.mockImplementation(fail)
    mockReplace.mockImplementation(fail)
    const { result, overwrite } = await renderOverwrite()

    expect(await overwrite()).toBeNull()
    expect(stored).toEqual([OLD_ENTRY])
    expect(result.current.entries).toEqual([OLD_ENTRY])
    expect(result.current.error).toBe(key)
    expect(result.current.saving).toBe(false)
    expect(mockDelete).not.toHaveBeenCalled()
  })

  it('returns null without invoking IPCs when uid is null', async () => {
    const { result } = renderHook(() => useAnalyzeFilterStore({ uid: null }))
    let returned: string | null = 'sentinel'
    await act(async () => {
      returned = await result.current.overwriteSnapshot('old-id', 'X', PAYLOAD)
    })
    expect(returned).toBeNull()
    expect(mockReplace).not.toHaveBeenCalled()
  })
})
