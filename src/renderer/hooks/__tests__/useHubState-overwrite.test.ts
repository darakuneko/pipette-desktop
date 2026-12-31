// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
//
// Overwriting a saved layout, with useHubState and useLayoutStore joined as
// App.tsx joins them, over an in-memory snapshot store: the entries are
// swapped by one store call, so a failed overwrite keeps the old layout.
// The new entry keeps the Hub link of the old one, and an entry with a link
// of its own is never matched to a Hub post by its title.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { renderHook, act, waitFor } from '@testing-library/react'
import { useHubState } from '../useHubState'
import { useLayoutStore } from '../useLayoutStore'
import type { ApplyVilResult } from '../keyboard-types'
import type { SnapshotMeta } from '../../../shared/types/snapshot-store'
import { VALID_VIL } from './fixtures/valid-vil'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}))

vi.mock('../useUploadConfirm', () => ({
  useUploadConfirm: () => ({ requestUploadOptions: vi.fn(), isOpen: false }),
}))

const OLD_ENTRY: SnapshotMeta = {
  id: 'old',
  label: 'Daily',
  filename: 'old.pipette',
  savedAt: '2026-01-01T00:00:00.000Z',
}

let stored: SnapshotMeta[] = []

const newEntry = (label: string, hubPostId?: string): SnapshotMeta => ({
  id: 'new',
  label,
  filename: 'new.pipette',
  savedAt: '2026-01-02T00:00:00.000Z',
  ...(hubPostId ? { hubPostId } : {}),
})

const api = {
  snapshotStoreList: vi.fn(),
  snapshotStoreSave: vi.fn(),
  snapshotStoreReplace: vi.fn(),
  snapshotStoreDelete: vi.fn(),
  snapshotStoreSetHubPostId: vi.fn(),
  hubGetOrigin: vi.fn(),
  hubFetchMyPosts: vi.fn(),
  hubFetchMyKeyboardPosts: vi.fn(),
  hubFetchAuthMe: vi.fn(),
  hubUpdatePost: vi.fn(),
  hubDeletePost: vi.fn(),
  hubPatchPost: vi.fn(),
  snapshotStoreRename: vi.fn(),
}

const originalVialAPI = window.vialAPI

beforeEach(() => {
  vi.clearAllMocks()
  stored = [OLD_ENTRY]
  api.snapshotStoreList.mockImplementation(async () => ({ success: true, entries: stored }))
  api.snapshotStoreSave.mockImplementation(async (_uid, _json, _name, label: string) => {
    const entry = newEntry(label)
    stored = [entry, ...stored]
    return { success: true, entry }
  })
  // As the store does: the new entry takes the link of the one it replaces,
  // and the handed-in post only when that one has none.
  api.snapshotStoreReplace.mockImplementation(
    async (_uid, oldId: string, _json, _name, label: string, _version, hubPostId?: string) => {
      const old = stored.find((e) => e.id === oldId)
      const entry = old?.hubPrivate
        ? { ...newEntry(label), hubPrivate: old.hubPrivate }
        : newEntry(label, old?.hubPostId ?? hubPostId)
      stored = [entry, ...stored.filter((e) => e.id !== oldId)]
      return { success: true, entry }
    },
  )
  api.snapshotStoreDelete.mockImplementation(async (_uid, id: string) => {
    stored = stored.filter((e) => e.id !== id)
    return { success: true }
  })
  api.snapshotStoreSetHubPostId.mockResolvedValue({ success: true })
  api.hubGetOrigin.mockResolvedValue('https://hub.example')
  api.hubFetchMyPosts.mockResolvedValue({ success: true, posts: [] })
  api.hubFetchMyKeyboardPosts.mockResolvedValue({ success: true, posts: [] })
  api.hubFetchAuthMe.mockResolvedValue({ success: false })
  api.hubUpdatePost.mockResolvedValue({ success: true, postId: 'post-1' })
  api.hubDeletePost.mockResolvedValue({ success: true })
  api.hubPatchPost.mockResolvedValue({ success: true })
  api.snapshotStoreRename.mockResolvedValue({ success: true })
  window.vialAPI = api as unknown as typeof window.vialAPI
})

afterEach(() => {
  window.vialAPI = originalVialAPI
})

const serialize = () => VALID_VIL
const applyVilFile = async (): Promise<ApplyVilResult> => ({ ok: true })
const loadEntryVilData = vi.fn(async () => VALID_VIL)
const buildHubPostParams = vi.fn(async (entry: { label: string }) => ({
  title: entry.label,
  keyboardName: 'Test KB',
  vilJson: '{}',
  pipetteJson: '{}',
  keymapC: '',
  pdfBase64: '',
  thumbnailBase64: '',
}))

async function renderOverwrite(hub: boolean) {
  const activityRef = { current: 0 }
  const rendered = renderHook(() => {
    const layoutStore = useLayoutStore({
      deviceUid: 'uid-1',
      deviceName: 'Test KB',
      serialize,
      applyVilFile,
      currentDefinition: null,
    })
    const hubState = useHubState({
      hubEnabled: hub,
      authenticated: hub,
      keyboardUid: 'uid-1',
      layoutStoreEntries: layoutStore.entries,
      layoutStoreRefreshEntries: layoutStore.refreshEntries,
      layoutStoreDeleteEntry: layoutStore.deleteEntry,
      layoutStoreReplaceLayout: layoutStore.replaceLayout,
      layoutStoreRenameEntry: layoutStore.renameEntry,
      deviceName: 'Test KB',
      effectiveIsDummy: false,
      loadEntryVilData,
      buildHubPostParams,
      activityCount: 7,
      pipetteFileSavedActivityRef: activityRef,
      vialProtocol: 6,
    })
    return { layoutStore, hubState }
  })
  await act(async () => {
    await rendered.result.current.layoutStore.refreshEntries()
  })
  if (hub) await waitFor(() => expect(rendered.result.current.hubState.hubConnected).toBe(true))

  const overwrite = () =>
    act(async () => {
      await rendered.result.current.hubState.handleOverwriteSave('old', 'Daily')
    })
  return { ...rendered, activityRef, overwrite }
}

describe('useHubState handleOverwriteSave', () => {
  const failures = [
    { name: 'is refused', fail: () => Promise.resolve({ success: false, error: 'Error: no space left' }) },
    { name: 'rejects', fail: () => Promise.reject(new Error('no space left')) },
  ]

  it.each(failures)('keeps the old layout and shows the error when the store call $name', async ({ fail }) => {
    api.snapshotStoreSave.mockImplementation(fail)
    api.snapshotStoreReplace.mockImplementation(fail)
    stored = [{ ...OLD_ENTRY, hubPostId: 'post-1' }]
    const { result, activityRef, overwrite } = await renderOverwrite(true)

    await overwrite()

    expect(stored).toEqual([{ ...OLD_ENTRY, hubPostId: 'post-1' }])
    expect(result.current.layoutStore.entries).toEqual(stored)
    expect(result.current.layoutStore.error).toBe('layoutStore.saveFailed')
    expect(result.current.layoutStore.saving).toBe(false)
    expect(api.snapshotStoreDelete).not.toHaveBeenCalled()
    expect(api.hubUpdatePost).not.toHaveBeenCalled()
    expect(activityRef.current).toBe(0)
  })

  it('swaps the entries in one call, carrying the Hub post, and updates the post', async () => {
    stored = [{ ...OLD_ENTRY, hubPostId: 'post-1' }]
    const { result, activityRef, overwrite } = await renderOverwrite(true)

    await overwrite()

    expect(api.snapshotStoreReplace).toHaveBeenCalledWith(
      'uid-1', 'old', JSON.stringify(VALID_VIL, null, 2), 'Test KB', 'Daily', VALID_VIL.version, 'post-1',
    )
    expect(api.snapshotStoreDelete).not.toHaveBeenCalled()
    expect(api.snapshotStoreSave).not.toHaveBeenCalled()
    expect(api.snapshotStoreSetHubPostId).not.toHaveBeenCalled()
    expect(result.current.layoutStore.entries).toEqual([newEntry('Daily', 'post-1')])
    expect(activityRef.current).toBe(7)
    expect(loadEntryVilData).toHaveBeenCalledWith('new')
    expect(api.hubUpdatePost).toHaveBeenCalledWith(expect.objectContaining({ title: 'Daily', postId: 'post-1' }))
    expect(result.current.hubState.hubUploadResult).toEqual({
      kind: 'success', message: 'hub.updateSuccess', entryId: 'new',
    })
  })

  it('carries a Hub post that is matched by its title', async () => {
    api.hubFetchMyKeyboardPosts.mockResolvedValue({ success: true, posts: [{ id: 'post-2', title: 'Daily' }] })
    const { overwrite } = await renderOverwrite(true)

    await overwrite()

    expect(api.snapshotStoreReplace.mock.calls[0][6]).toBe('post-2')
    expect(api.hubUpdatePost).toHaveBeenCalledWith(expect.objectContaining({ postId: 'post-2' }))
  })

  it('carries the Hub post without updating it while the Hub is not ready', async () => {
    stored = [{ ...OLD_ENTRY, hubPostId: 'post-1' }]
    const { activityRef, overwrite } = await renderOverwrite(false)

    await overwrite()

    expect(stored).toEqual([newEntry('Daily', 'post-1')])
    expect(api.hubUpdatePost).not.toHaveBeenCalled()
    expect(activityRef.current).toBe(7)
  })
})

describe('useHubState with a privately linked layout', () => {
  const privateLink = { id: 'priv-1', url: '/api/private/files/priv-1?token=t', expiresAt: null }

  beforeEach(() => {
    stored = [{ ...OLD_ENTRY, hubPrivate: privateLink }]
    api.hubFetchMyKeyboardPosts.mockResolvedValue({ success: true, posts: [{ id: 'post-2', title: 'Daily' }] })
  })

  it('keeps the private link on an overwrite and leaves a post of the same title alone', async () => {
    const { result, overwrite } = await renderOverwrite(true)

    await overwrite()

    expect(api.snapshotStoreReplace.mock.calls[0][6]).toBeUndefined()
    expect(result.current.layoutStore.entries).toEqual([{ ...newEntry('Daily'), hubPrivate: privateLink }])
    expect(api.hubUpdatePost).not.toHaveBeenCalled()
  })

  it('does not update a post by title when the store kept a link the list did not have', async () => {
    stored = [OLD_ENTRY]
    api.snapshotStoreReplace.mockResolvedValue({
      success: true,
      entry: { ...newEntry('Daily'), hubPrivate: privateLink },
    })
    const { overwrite } = await renderOverwrite(true)

    await overwrite()

    expect(api.hubUpdatePost).not.toHaveBeenCalled()
  })

  it('leaves a post of the same title alone on a delete', async () => {
    const { result } = await renderOverwrite(true)

    await act(async () => {
      await result.current.hubState.handleDeleteEntry('old')
    })

    expect(stored).toEqual([])
    expect(api.hubDeletePost).not.toHaveBeenCalled()
  })

  it('leaves a post of the same title alone on a rename', async () => {
    const { result } = await renderOverwrite(true)

    await act(async () => {
      await result.current.hubState.handleRenameEntry('old', 'Weekly')
    })

    expect(api.snapshotStoreRename).toHaveBeenCalledWith('uid-1', 'old', 'Weekly')
    expect(api.hubPatchPost).not.toHaveBeenCalled()
  })
})
