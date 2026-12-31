// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
//
// The Hub upload modal of a saved Analyze filter: an entry linked to a post,
// public or private, is updated rather than uploaded anew.

import { describe, it, expect, vi, afterEach } from 'vitest'
import { renderHook, act, waitFor } from '@testing-library/react'
import { useAnalyzePaneStoreActions, type UseAnalyzePaneStoreActionsOptions } from '../use-analyze-pane-store-actions'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}))
vi.mock('../analyze-thumbnail', () => ({ generateAnalyzeThumbnail: () => '' }))

const originalVialAPI = window.vialAPI

afterEach(() => {
  window.vialAPI = originalVialAPI
})

const lookup = { ensure: vi.fn(), getMap: () => null, getName: () => '' }
const options = {
  selectedUid: 'kb',
  selected: { uid: 'kb', productName: 'KB', vendorId: 1, productId: 2 },
  range: { fromMs: 0, toMs: 1 },
  layoutComparisonFilter: { sourceLayoutId: 'qwerty', targetLayoutId: null },
  layoutLookup: lookup,
  fingerAssignments: {},
  keymapSnapshot: null,
  exportCtx: null,
} as unknown as UseAnalyzePaneStoreActionsOptions

const link = { id: 'p', url: '/u', expiresAt: null }

describe('useAnalyzePaneStoreActions upload modal', () => {
  it.each([
    { entry: 'a public post', fields: { hubPostId: 'post' }, existing: true },
    { entry: 'a private post', fields: { hubPrivate: link }, existing: true },
    { entry: 'no post', fields: {}, existing: false },
  ])('takes an entry with $entry as existing: $existing', async ({ fields, existing }) => {
    window.vialAPI = {
      analyzeFilterStoreList: vi.fn().mockResolvedValue({
        success: true,
        entries: [{ id: 'f', label: 'F', filename: 'f.json', savedAt: '', ...fields }],
      }),
      hubGetOrigin: vi.fn().mockResolvedValue('https://hub.example'),
    } as unknown as typeof window.vialAPI
    const { result } = renderHook(() => useAnalyzePaneStoreActions(options))
    await waitFor(() => expect(result.current.filterStore.entries).toHaveLength(1))

    act(() => { result.current.setModalState({ kind: 'upload', entryId: 'f' }) })

    expect(result.current.modalUploadProps?.isExisting).toBe(existing)
  })
})
