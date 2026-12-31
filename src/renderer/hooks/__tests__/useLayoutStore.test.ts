// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { renderHook, act } from '@testing-library/react'
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { useLayoutStore, type UseLayoutStoreOptions } from '../useLayoutStore'
import type { ApplyVilResult } from '../keyboard-types'
import {
  VALID_VIL,
  VALID_VIL_JSON,
} from './fixtures/valid-vil'
import type { SnapshotMeta } from '../../../shared/types/snapshot-store'
import { snapshotsApi } from '../../../tauri-shim/api/snapshots'

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => key,
  }),
}))

const mockSnapshotStoreList = vi.fn()
const mockSnapshotStoreSave = vi.fn()
const mockSnapshotStoreReplace = vi.fn()
const mockSnapshotStoreLoad = vi.fn()
const mockSnapshotStoreUpdate = vi.fn()
const mockSnapshotStoreRename = vi.fn()
const mockSnapshotStoreDelete = vi.fn()

const MOCK_ENTRY: SnapshotMeta = {
  id: 'entry-1',
  label: 'Test Save',
  filename: 'TestKB_2026-01-01T00-00-00-000Z.pipette',
  savedAt: '2026-01-01T00:00:00.000Z',
}

const originalVialAPI = window.vialAPI

function installVialAPI(members: object): void {
  window.vialAPI = { ...(window.vialAPI ?? {}), ...members } as unknown as typeof window.vialAPI
}

// Both vialAPI implementations answer from the same spies: a plain
// mock, and the Tauri shim's snapshot members over a mocked Tauri IPC, whose
// commands hand their arguments to the spies in the members' order.
const backends = [
  {
    name: 'plain mock',
    install: () =>
      installVialAPI({
        snapshotStoreList: mockSnapshotStoreList,
        snapshotStoreSave: mockSnapshotStoreSave,
        snapshotStoreReplace: mockSnapshotStoreReplace,
        snapshotStoreLoad: mockSnapshotStoreLoad,
        snapshotStoreUpdate: mockSnapshotStoreUpdate,
        snapshotStoreRename: mockSnapshotStoreRename,
        snapshotStoreDelete: mockSnapshotStoreDelete,
      }),
  },
  {
    name: 'Tauri shim over mockIPC',
    install: () => {
      mockIPC((cmd, payload) => {
        const a = payload as Record<string, unknown>
        switch (cmd) {
          case 'snapshot_store_list': return mockSnapshotStoreList(a.uid)
          case 'snapshot_store_save': return mockSnapshotStoreSave(a.uid, a.json, a.deviceName, a.label, a.vilVersion)
          case 'snapshot_store_replace':
            return mockSnapshotStoreReplace(a.uid, a.entryId, a.json, a.deviceName, a.label, a.vilVersion, a.hubPostId)
          case 'snapshot_store_load': return mockSnapshotStoreLoad(a.uid, a.entryId)
          case 'snapshot_store_update':
            return mockSnapshotStoreUpdate(a.uid, a.entryId, a.json, a.vilVersion, a.options)
          case 'snapshot_store_rename': return mockSnapshotStoreRename(a.uid, a.entryId, a.newLabel)
          case 'snapshot_store_delete': return mockSnapshotStoreDelete(a.uid, a.entryId)
          default: throw new Error(`unexpected command ${cmd}`)
        }
      })
      installVialAPI({ ...snapshotsApi })
    },
  },
]

beforeEach(() => {
  vi.clearAllMocks()
})

afterEach(() => {
  clearMocks()
  vi.restoreAllMocks()
  window.vialAPI = originalVialAPI
})

function createHookOptions(overrides?: Partial<UseLayoutStoreOptions>) {
  return {
    deviceUid: VALID_VIL.uid,
    deviceName: 'Test Keyboard',
    serialize: vi.fn(() => VALID_VIL),
    applyVilFile: vi.fn(async (): Promise<ApplyVilResult> => ({ ok: true })),
    currentDefinition: null,
    ...overrides,
  }
}

describe.each(backends)('useLayoutStore ($name)', (backend) => {
  beforeEach(() => {
    backend.install()
  })

  describe('useLayoutStore – refreshEntries', () => {
    it('fetches entries from vialAPI', async () => {
      mockSnapshotStoreList.mockResolvedValueOnce({
        success: true,
        entries: [MOCK_ENTRY],
      })
      const opts = createHookOptions()
      const { result } = renderHook(() => useLayoutStore(opts))

      await act(async () => {
        await result.current.refreshEntries()
      })

      expect(mockSnapshotStoreList).toHaveBeenCalledWith(VALID_VIL.uid)
      expect(result.current.entries).toEqual([MOCK_ENTRY])
    })

    it('does not crash on list failure', async () => {
      mockSnapshotStoreList.mockRejectedValueOnce(new Error('fail'))
      const opts = createHookOptions()
      const { result } = renderHook(() => useLayoutStore(opts))

      await act(async () => {
        await result.current.refreshEntries()
      })

      expect(result.current.entries).toEqual([])
    })
  })

  describe('useLayoutStore – saveLayout', () => {
    it('serializes and saves via vialAPI', async () => {
      mockSnapshotStoreSave.mockResolvedValueOnce({ success: true, entry: MOCK_ENTRY })
      mockSnapshotStoreList.mockResolvedValueOnce({ success: true, entries: [MOCK_ENTRY] })
      const opts = createHookOptions()
      const { result } = renderHook(() => useLayoutStore(opts))

      let ok: string | null | undefined
      await act(async () => {
        ok = await result.current.saveLayout('My Label')
      })

      expect(ok).toBe('entry-1')
      expect(opts.serialize).toHaveBeenCalledOnce()
      expect(mockSnapshotStoreSave).toHaveBeenCalledWith(
        VALID_VIL.uid,
        JSON.stringify(VALID_VIL, null, 2),
        'Test Keyboard',
        'My Label',
        VALID_VIL.version,
      )
    })

    it('returns false and sets error on failure', async () => {
      mockSnapshotStoreSave.mockResolvedValueOnce({ success: false, error: 'disk full' })
      const opts = createHookOptions()
      const { result } = renderHook(() => useLayoutStore(opts))

      let ok: string | null | undefined
      await act(async () => {
        ok = await result.current.saveLayout('test')
      })

      expect(ok).toBeNull()
      expect(result.current.error).toBe('layoutStore.saveFailed')
    })

    it('manages saving flag', async () => {
      let resolveIpc!: (v: unknown) => void
      mockSnapshotStoreSave.mockReturnValueOnce(
        new Promise((r) => { resolveIpc = r }),
      )
      const opts = createHookOptions()
      const { result } = renderHook(() => useLayoutStore(opts))

      expect(result.current.saving).toBe(false)

      let promise: Promise<string | null>
      act(() => {
        promise = result.current.saveLayout('test')
      })
      expect(result.current.saving).toBe(true)

      await act(async () => {
        resolveIpc({ success: true, entry: MOCK_ENTRY })
        await promise!
      })
      expect(result.current.saving).toBe(false)
    })
  })

  describe('useLayoutStore – loadLayout', () => {
    it('loads and applies a valid VilFile', async () => {
      mockSnapshotStoreLoad.mockResolvedValueOnce({
        success: true,
        data: VALID_VIL_JSON,
      })
      const opts = createHookOptions()
      const { result } = renderHook(() => useLayoutStore(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout('entry-1')
      })

      expect(ok).toBe(true)
      expect(opts.applyVilFile).toHaveBeenCalledOnce()
      expect(opts.applyVilFile).toHaveBeenCalledWith(VALID_VIL)
    })

    // A stored v1 file, rewritten as v2 only once it is on the keyboard.
    const v1Json = JSON.stringify({ ...VALID_VIL, version: undefined })
    const definition = { matrix: { rows: 1, cols: 1 }, layouts: { keymap: [['0,0']] } }

    async function loadV1(applyVilFile: () => Promise<ApplyVilResult>): Promise<boolean | undefined> {
      mockSnapshotStoreLoad.mockResolvedValueOnce({ success: true, data: v1Json })
      const opts = createHookOptions({ applyVilFile: vi.fn(applyVilFile), currentDefinition: definition })
      const { result } = renderHook(() => useLayoutStore(opts))
      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout('entry-1')
      })
      return ok
    }

    it('rewrites a v1 file as v2 after it applied, against the text it read', async () => {
      const calls: string[] = []
      mockSnapshotStoreUpdate.mockImplementationOnce(async () => {
        calls.push('update')
        return { success: true }
      })

      expect(await loadV1(async () => {
        calls.push('apply')
        return { ok: true }
      })).toBe(true)

      await vi.waitFor(() => expect(mockSnapshotStoreUpdate).toHaveBeenCalledOnce())
      const [uid, entryId, json, version, options] = mockSnapshotStoreUpdate.mock.calls[0]
      expect([uid, entryId, version, options]).toEqual([VALID_VIL.uid, 'entry-1', 2, { migrateFrom: v1Json }])
      expect(JSON.parse(json as string).definition).toEqual(definition)
      expect(calls).toEqual(['apply', 'update'])
    })

    it.each<[string, () => Promise<ApplyVilResult>]>([
      ['the unlock is cancelled', async () => { throw new Error('Unlock cancelled') }],
      ['the keyboard was put back', async () => ({ ok: false, rolledBack: true })],
      ['the macros do not fit', async () => ({ ok: false, reason: 'macrosTooLarge' })],
    ])('leaves a v1 file as it is when %s', async (_, applyVilFile) => {
      expect(await loadV1(applyVilFile)).toBe(false)

      expect(mockSnapshotStoreUpdate).not.toHaveBeenCalled()
    })

    it('returns false when IPC fails', async () => {
      mockSnapshotStoreLoad.mockResolvedValueOnce({
        success: false,
        error: 'not found',
      })
      const opts = createHookOptions()
      const { result } = renderHook(() => useLayoutStore(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout('bad-id')
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('layoutStore.loadFailed')
    })

    it('returns false when data is invalid VilFile', async () => {
      mockSnapshotStoreLoad.mockResolvedValueOnce({
        success: true,
        data: '{"foo":"bar"}',
      })
      const opts = createHookOptions()
      const { result } = renderHook(() => useLayoutStore(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout('entry-1')
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('layoutStore.loadFailed')
      expect(opts.applyVilFile).not.toHaveBeenCalled()
    })

    // applyVilFile resolving { ok: false, ... } (a failed-and-possibly-rolled-
    // back HID apply) is distinct from the parse/format-error path above,
    // which always maps to the generic layoutStore.loadFailed.
    it('sets error.applyRolledBack when applyVilFile resolves rolledBack: true', async () => {
      mockSnapshotStoreLoad.mockResolvedValueOnce({ success: true, data: VALID_VIL_JSON })
      const opts = createHookOptions({
        applyVilFile: vi.fn(async (): Promise<ApplyVilResult> => ({ ok: false, rolledBack: true })),
      })
      const { result } = renderHook(() => useLayoutStore(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout('entry-1')
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.applyRolledBack')
    })

    it('says that the macros do not fit when applyVilFile refuses the file', async () => {
      mockSnapshotStoreLoad.mockResolvedValueOnce({ success: true, data: VALID_VIL_JSON })
      const opts = createHookOptions({
        applyVilFile: vi.fn(async (): Promise<ApplyVilResult> => ({ ok: false, reason: 'macrosTooLarge' })),
      })
      const { result } = renderHook(() => useLayoutStore(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout('entry-1')
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.macrosTooLarge')
    })

    it('sets error.applyNotRolledBack when applyVilFile resolves rolledBack: false', async () => {
      mockSnapshotStoreLoad.mockResolvedValueOnce({ success: true, data: VALID_VIL_JSON })
      const opts = createHookOptions({
        applyVilFile: vi.fn(async (): Promise<ApplyVilResult> => ({ ok: false, rolledBack: false })),
      })
      const { result } = renderHook(() => useLayoutStore(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.loadLayout('entry-1')
      })

      expect(ok).toBe(false)
      expect(result.current.error).toBe('error.applyNotRolledBack')
    })

    it('manages loading flag', async () => {
      let resolveIpc!: (v: unknown) => void
      mockSnapshotStoreLoad.mockReturnValueOnce(
        new Promise((r) => { resolveIpc = r }),
      )
      const opts = createHookOptions()
      const { result } = renderHook(() => useLayoutStore(opts))

      expect(result.current.loading).toBe(false)

      let promise: Promise<boolean>
      act(() => {
        promise = result.current.loadLayout('entry-1')
      })
      expect(result.current.loading).toBe(true)

      await act(async () => {
        resolveIpc({ success: true, data: VALID_VIL_JSON })
        await promise!
      })
      expect(result.current.loading).toBe(false)
    })
  })

  describe('useLayoutStore – replaceLayout', () => {
    it('replaces the entry in one call, refreshes and answers the new entry', async () => {
      const replaced = { ...MOCK_ENTRY, id: 'entry-2' }
      mockSnapshotStoreReplace.mockResolvedValueOnce({ success: true, entry: replaced })
      mockSnapshotStoreList.mockResolvedValueOnce({ success: true, entries: [replaced] })
      const opts = createHookOptions()
      const { result } = renderHook(() => useLayoutStore(opts))

      let entry: SnapshotMeta | null | undefined
      await act(async () => {
        entry = await result.current.replaceLayout('entry-1', 'My Label', 'post-1')
      })

      expect(entry).toEqual(replaced)
      expect(mockSnapshotStoreReplace).toHaveBeenCalledWith(
        VALID_VIL.uid, 'entry-1', JSON.stringify(VALID_VIL, null, 2), 'Test Keyboard', 'My Label',
        VALID_VIL.version, 'post-1',
      )
      expect(result.current.entries).toEqual([replaced])
      expect(result.current.error).toBeNull()
      expect(result.current.saving).toBe(false)
    })

    it.each([
      ['max entries reached', 'layoutStore.maxEntriesReached'],
      ['Error: no space left', 'layoutStore.saveFailed'],
    ])('reports "%s" and answers null', async (error, key) => {
      mockSnapshotStoreReplace.mockResolvedValueOnce({ success: false, error })
      const opts = createHookOptions()
      const { result } = renderHook(() => useLayoutStore(opts))

      let entry: SnapshotMeta | null | undefined
      await act(async () => {
        entry = await result.current.replaceLayout('entry-1', 'My Label')
      })

      expect(entry).toBeNull()
      expect(result.current.error).toBe(key)
    })
  })

  describe('useLayoutStore – renameEntry', () => {
    it('renames and refreshes', async () => {
      mockSnapshotStoreRename.mockResolvedValueOnce({ success: true })
      mockSnapshotStoreList.mockResolvedValueOnce({
        success: true,
        entries: [{ ...MOCK_ENTRY, label: 'Renamed' }],
      })
      const opts = createHookOptions()
      const { result } = renderHook(() => useLayoutStore(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.renameEntry('entry-1', 'Renamed')
      })

      expect(ok).toBe(true)
      expect(mockSnapshotStoreRename).toHaveBeenCalledWith(VALID_VIL.uid, 'entry-1', 'Renamed')
    })

    it('returns false on failure', async () => {
      mockSnapshotStoreRename.mockResolvedValueOnce({ success: false })
      const opts = createHookOptions()
      const { result } = renderHook(() => useLayoutStore(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.renameEntry('entry-1', 'New')
      })

      expect(ok).toBe(false)
    })
  })

  describe('useLayoutStore – deleteEntry', () => {
    it('deletes and refreshes', async () => {
      mockSnapshotStoreDelete.mockResolvedValueOnce({ success: true })
      mockSnapshotStoreList.mockResolvedValueOnce({ success: true, entries: [] })
      const opts = createHookOptions()
      const { result } = renderHook(() => useLayoutStore(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.deleteEntry('entry-1')
      })

      expect(ok).toBe(true)
      expect(mockSnapshotStoreDelete).toHaveBeenCalledWith(VALID_VIL.uid, 'entry-1')
    })

    it('returns false on failure', async () => {
      mockSnapshotStoreDelete.mockRejectedValueOnce(new Error('fail'))
      const opts = createHookOptions()
      const { result } = renderHook(() => useLayoutStore(opts))

      let ok: boolean | undefined
      await act(async () => {
        ok = await result.current.deleteEntry('entry-1')
      })

      expect(ok).toBe(false)
    })
  })

  describe('useLayoutStore – clearError', () => {
    it('clears a set error', async () => {
      mockSnapshotStoreSave.mockResolvedValueOnce({ success: false, error: 'disk full' })
      const opts = createHookOptions()
      const { result } = renderHook(() => useLayoutStore(opts))

      await act(async () => {
        await result.current.saveLayout('test')
      })
      expect(result.current.error).toBe('layoutStore.saveFailed')

      act(() => {
        result.current.clearError()
      })

      expect(result.current.error).toBeNull()
    })
  })
})
