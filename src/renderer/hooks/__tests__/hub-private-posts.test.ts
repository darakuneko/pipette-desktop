// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
//
// Which posts are left on the Hub, and which entries link them, after a post
// is replaced or its entry deleted: for saved layouts, favorites and Analyze
// filters, over a fake Hub and in-memory stores.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { renderHook, act, waitFor } from '@testing-library/react'
import { useHubState } from '../useHubState'
import { useLayoutStore } from '../useLayoutStore'
import { useAnalyzeFilterStore, type UploadAnalyticsToHubInput } from '../useAnalyzeFilterStore'
import type { ApplyVilResult } from '../keyboard-types'
import type { HubPrivateLink } from '../../../shared/types/hub-private'
import { VALID_VIL } from './fixtures/valid-vil'

const { mockRequestUploadOptions } = vi.hoisted(() => ({ mockRequestUploadOptions: vi.fn() }))

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}))
vi.mock('../useUploadConfirm', () => ({
  useUploadConfirm: () => ({ requestUploadOptions: mockRequestUploadOptions, isOpen: false }),
}))

interface Entry {
  id: string
  label: string
  filename: string
  savedAt: string
  hubPostId?: string
  hubPrivate?: HubPrivateLink
}

/** The posts on the Hub. */
let posts: Set<string>
let entries: Entry[]
let uploadFails: boolean
/** Ids of the posts the Hub refuses to delete. */
let undeletable: Set<string>
/** Link fields the store refuses to record. */
let unrecordable: Set<'hubPostId' | 'hubPrivate'>
let entryDeleteFails: boolean
/** The public posts of the connected keyboard. */
let keyboardPosts: { id: string; title: string }[]
/** While set, an upload waits for it. */
let uploadGate: Promise<void> | null
let made: number

const linkOf = (id: string): HubPrivateLink => ({ id, url: `/api/private/files/${id}?token=t`, expiresAt: null })

async function upload(): Promise<string | null> {
  if (uploadGate) await uploadGate
  if (uploadFails) return null
  const id = `new-${++made}`
  posts.add(id)
  return id
}

const uploadPublic = async () => {
  const id = await upload()
  return id ? { success: true, postId: id } : { success: false, error: 'upload refused' }
}
const uploadPrivate = async () => {
  const id = await upload()
  return id ? { success: true, ...linkOf(id) } : { success: false, error: 'upload refused' }
}
const remove = async (id: string) => {
  if (undeletable.has(id)) return { success: false, error: 'delete refused' }
  posts.delete(id)
  return { success: true }
}

/** As the stores do: a link goes to the entry of the id, and one of the two
 *  replaces the other. A gone entry takes it unseen. */
function setLink(id: string, link: Pick<Entry, 'hubPostId' | 'hubPrivate'>) {
  if (unrecordable.has(link.hubPrivate ? 'hubPrivate' : 'hubPostId')) return { success: false, error: 'disk full' }
  entries = entries.map((e) => (e.id === id ? { ...e, hubPostId: undefined, hubPrivate: undefined, ...link } : e))
  return { success: true }
}
const list = async () => ({ success: true, entries })
const removeEntry = (id: string) => {
  if (entryDeleteFails) return { success: false, error: 'disk full' }
  entries = entries.filter((e) => e.id !== id)
  return { success: true }
}

const api = {
  hubGetOrigin: async () => 'https://hub.example',
  hubFetchMyPosts: async () => ({ success: true, posts: [] }),
  hubFetchMyKeyboardPosts: async () => ({ success: true, posts: keyboardPosts }),
  hubFetchAuthMe: async () => ({ success: false }),
  hubUploadPost: uploadPublic,
  hubUploadPrivatePost: uploadPrivate,
  hubUploadFavoritePost: uploadPublic,
  hubUploadPrivateFavoritePost: uploadPrivate,
  // The backend links a public Analyze post itself.
  hubUploadAnalyticsPost: async (params: { entryId: string }) => {
    const result = await uploadPublic()
    if (result.success) setLink(params.entryId, { hubPostId: result.postId })
    return result
  },
  hubUploadPrivateAnalyticsPost: uploadPrivate,
  hubDeletePost: vi.fn(remove),
  hubDeletePrivatePost: vi.fn((_kind: string, id: string) => remove(id)),
  snapshotStoreList: list,
  snapshotStoreDelete: async (_uid: string, id: string) => removeEntry(id),
  snapshotStoreReplace: async (_uid: string, id: string) => {
    const old = entries.find((e) => e.id === id)!
    const entry = { ...old, id: 'overwritten' }
    entries = [entry, ...entries.filter((e) => e.id !== id)]
    return { success: true, entry }
  },
  snapshotStoreSetHubPostId: async (_uid: string, id: string, hubPostId: string) => setLink(id, { hubPostId }),
  snapshotStoreSetHubPrivate: async (_uid: string, id: string, hubPrivate: HubPrivateLink) => setLink(id, { hubPrivate }),
  favoriteStoreList: list,
  favoriteStoreSetHubPostId: async (_type: string, id: string, hubPostId: string) => setLink(id, { hubPostId }),
  favoriteStoreSetHubPrivate: async (_type: string, id: string, hubPrivate: HubPrivateLink) => setLink(id, { hubPrivate }),
  analyzeFilterStoreList: list,
  analyzeFilterStoreDelete: async (_uid: string, id: string) => removeEntry(id),
  analyzeFilterStoreSetHubPostId: async (_uid: string, id: string, hubPostId: string) => setLink(id, { hubPostId }),
  analyzeFilterStoreSetHubPrivate: async (_uid: string, id: string, hubPrivate: HubPrivateLink) => setLink(id, { hubPrivate }),
}

const originalVialAPI = window.vialAPI

const ENTRY: Entry = { id: 'e-1', label: 'Mine', filename: 'e.json', savedAt: '2026-01-01T00:00:00.000Z' }
const PRIVATE = { ...ENTRY, hubPrivate: linkOf('old') }
const PUBLIC = { ...ENTRY, hubPostId: 'old' }

beforeEach(() => {
  posts = new Set(['old'])
  entries = [PRIVATE]
  uploadFails = false
  undeletable = new Set()
  unrecordable = new Set()
  entryDeleteFails = false
  keyboardPosts = []
  uploadGate = null
  made = 0
  api.hubDeletePost.mockClear()
  api.hubDeletePrivatePost.mockClear()
  window.vialAPI = api as unknown as typeof window.vialAPI
  vi.spyOn(console, 'warn').mockImplementation(() => {})
})

afterEach(() => {
  window.vialAPI = originalVialAPI
  vi.restoreAllMocks()
})

const serialize = () => VALID_VIL
const applyVilFile = async (): Promise<ApplyVilResult> => ({ ok: true })
const loadEntryVilData = async () => VALID_VIL
const buildHubPostParams = async (entry: { label: string }) => ({
  title: entry.label, keyboardName: 'KB', vilJson: '{}', pipetteJson: '{}', keymapC: '', pdfBase64: '', thumbnailBase64: '',
})

/** useHubState joined with the layout store, as App.tsx joins them. */
async function renderHubState(hubEnabled = true) {
  const rendered = renderHook(() => {
    const layoutStore = useLayoutStore({
      deviceUid: 'kb', deviceName: 'KB', serialize, applyVilFile, currentDefinition: null,
    })
    const hub = useHubState({
      hubEnabled,
      authenticated: hubEnabled,
      keyboardUid: 'kb',
      layoutStoreEntries: layoutStore.entries,
      layoutStoreRefreshEntries: layoutStore.refreshEntries,
      layoutStoreDeleteEntry: layoutStore.deleteEntry,
      layoutStoreReplaceLayout: layoutStore.replaceLayout,
      layoutStoreRenameEntry: layoutStore.renameEntry,
      deviceName: 'KB',
      effectiveIsDummy: false,
      loadEntryVilData,
      buildHubPostParams,
      activityCount: 0,
      pipetteFileSavedActivityRef: { current: 0 },
      vialProtocol: 6,
    })
    return { layoutStore, hub }
  })
  await act(async () => { await rendered.result.current.layoutStore.refreshEntries() })
  if (hubEnabled) await waitFor(() => expect(rendered.result.current.hub.hubConnected).toBe(true))
  return rendered
}

async function renderFilterStore() {
  const rendered = renderHook(() => useAnalyzeFilterStore({ uid: 'kb' }))
  await act(async () => { await rendered.result.current.refreshEntries() })
  return rendered
}

const INPUT: UploadAnalyticsToHubInput = {
  entryId: 'e-1', title: 'Mine', thumbnailBase64: '', fingerOverrides: {}, layoutComparisonInputs: null,
  keyboard: { productName: 'KB', vendorId: 1, productId: 2 },
}

/** "Update on Hub" of the entry in each of the three places. */
const UPDATES = [
  {
    what: 'a layout',
    run: async () => {
      const { result } = await renderHubState()
      await act(async () => { await result.current.hub.handleUpdateOnHub('e-1') })
      return () => result.current.hub.hubUploadResult?.kind
    },
  },
  {
    what: 'a favorite',
    run: async () => {
      const { result } = await renderHubState()
      await act(async () => { await result.current.hub.handleFavUpdateOnHub('macro', 'e-1') })
      return () => result.current.hub.favHubUploadResult?.kind
    },
  },
  {
    what: 'an Analyze filter',
    run: async () => {
      const { result } = await renderFilterStore()
      await act(async () => { await result.current.updateEntryOnHub(INPUT) })
      return () => result.current.hubUploadResult?.kind
    },
  },
]

const SWITCHES = [
  { from: 'private', to: 'private', start: PRIVATE },
  { from: 'private', to: 'public', start: PRIVATE },
  { from: 'public', to: 'private', start: PUBLIC },
]

const linked = () => entries[0].hubPrivate?.id ?? entries[0].hubPostId

describe.each(UPDATES)('Update on Hub of $what', ({ run }) => {
  describe.each(SWITCHES)('$from to $to', ({ to, start }) => {
    beforeEach(() => {
      entries = [start]
      mockRequestUploadOptions.mockResolvedValue({ visibility: to, expiresInDays: 7 })
    })

    it('links the new post and deletes the old one', async () => {
      const outcome = await run()

      expect([...posts]).toEqual(['new-1'])
      expect(linked()).toBe('new-1')
      expect(!!entries[0].hubPrivate).toBe(to === 'private')
      expect(outcome()).toBe('success')
    })

    it('keeps the old post and its link when the upload fails', async () => {
      uploadFails = true

      const outcome = await run()

      expect([...posts]).toEqual(['old'])
      expect(linked()).toBe('old')
      expect(outcome()).toBe('error')
    })

  })

  it.each(SWITCHES.filter((s) => s.from === 'private'))(
    'succeeds and logs it when the old private post cannot be deleted ($from to $to)',
    async ({ to, start }) => {
      entries = [start]
      mockRequestUploadOptions.mockResolvedValue({ visibility: to, expiresInDays: 7 })
      undeletable = new Set(['old'])

      const outcome = await run()

      expect(linked()).toBe('new-1')
      expect(outcome()).toBe('success')
      expect(console.warn).toHaveBeenCalledWith(expect.stringContaining('old'), 'delete refused')
    },
  )

  // A post that stays public must not look private.
  describe('public to private, when the public post cannot be deleted', () => {
    beforeEach(() => {
      entries = [PUBLIC]
      undeletable = new Set(['old'])
      mockRequestUploadOptions.mockResolvedValue({ visibility: 'private', expiresInDays: 7 })
    })

    it('puts the public link back, deletes the new post and reports the failure', async () => {
      const outcome = await run()

      expect([...posts]).toEqual(['old'])
      expect(entries[0].hubPostId).toBe('old')
      expect(entries[0].hubPrivate).toBeUndefined()
      expect(outcome()).toBe('error')
    })

    it('keeps both posts and reports the failure when the link cannot be put back', async () => {
      unrecordable = new Set(['hubPostId'])

      const outcome = await run()

      expect([...posts].sort()).toEqual(['new-1', 'old'])
      expect(linked()).toBe('new-1')
      expect(outcome()).toBe('error')
      expect(console.warn).toHaveBeenCalledWith(expect.stringContaining('old'), 'delete refused')
    })
  })

  // Two devices that overwrote one entry leave two entries with one link.
  it.each([
    { kind: 'private', start: PRIVATE, to: 'private' },
    { kind: 'public', start: PUBLIC, to: 'private' },
  ])('keeps a $kind post that another entry links', async ({ start, to }) => {
    entries = [start, { ...start, id: 'e-2', label: 'Other' }]
    mockRequestUploadOptions.mockResolvedValue({ visibility: to, expiresInDays: 7 })

    const outcome = await run()

    expect([...posts].sort()).toEqual(['new-1', 'old'])
    expect(linked()).toBe('new-1')
    expect(outcome()).toBe('success')
  })
})

describe('a layout whose public post is found by its title', () => {
  beforeEach(() => {
    keyboardPosts = [{ id: 'old', title: 'Mine' }]
    mockRequestUploadOptions.mockResolvedValue({ visibility: 'private', expiresInDays: 7 })
  })

  async function update() {
    const { result } = await renderHubState()
    await act(async () => { await result.current.hub.handleUpdateOnHub('e-1') })
  }

  it('deletes the post when no other layout shows it', async () => {
    entries = [ENTRY]

    await update()

    expect([...posts]).toEqual(['new-1'])
  })

  it('keeps the post that another layout of the title shows', async () => {
    entries = [PUBLIC, { ...ENTRY, id: 'e-2' }]

    await update()

    expect([...posts].sort()).toEqual(['new-1', 'old'])
  })
})

describe('an entry overwritten or deleted while its post is updated', () => {
  let release: () => void

  beforeEach(() => {
    mockRequestUploadOptions.mockResolvedValue({ visibility: 'private', expiresInDays: 7 })
    uploadGate = new Promise((resolve) => { release = resolve })
  })

  it('keeps the post the overwrite carried over, and no other', async () => {
    const { result } = await renderHubState()
    let update!: Promise<void>
    act(() => { update = result.current.hub.handleUpdateOnHub('e-1') })

    await act(async () => { await result.current.hub.handleOverwriteSave('e-1', 'Mine') })
    release()
    await act(async () => { await update })

    expect(entries.map((e) => e.id)).toEqual(['overwritten'])
    expect(linked()).toBe('old')
    expect([...posts]).toEqual(['old'])
  })

  it('leaves no post when the entry was deleted', async () => {
    const { result } = await renderHubState()
    let update!: Promise<void>
    act(() => { update = result.current.hub.handleUpdateOnHub('e-1') })

    await act(async () => { await result.current.hub.handleDeleteEntry('e-1') })
    release()
    await act(async () => { await update })

    expect([...posts]).toEqual([])
  })
})

describe('deleting an entry with a private link', () => {
  it('deletes the post of a layout', async () => {
    const { result } = await renderHubState()

    await act(async () => { await result.current.hub.handleDeleteEntry('e-1') })

    expect(entries).toEqual([])
    expect([...posts]).toEqual([])
  })

  it('leaves the post of a layout while the Hub is not ready, as a public one', async () => {
    const { result } = await renderHubState(false)

    await act(async () => { await result.current.hub.handleDeleteEntry('e-1') })

    expect(entries).toEqual([])
    expect([...posts]).toEqual(['old'])
  })

  it.each([
    { outcome: 'deletes it', fails: false, left: [] },
    { outcome: 'deletes the entry also when that fails', fails: true, left: ['old'] },
  ])('of an Analyze filter $outcome', async ({ fails, left }) => {
    if (fails) undeletable = new Set(['old'])
    const { result } = await renderFilterStore()

    await act(async () => { await result.current.deleteEntry('e-1') })

    expect(entries).toEqual([])
    expect([...posts]).toEqual(left)
  })
})

describe('deleting one of two entries with one post', () => {
  it.each([
    { kind: 'private', entry: PRIVATE },
    { kind: 'public', entry: PUBLIC },
  ])('keeps the $kind post for the other layout', async ({ entry }) => {
    entries = [entry, { ...entry, id: 'e-2', label: 'Other' }]
    const { result } = await renderHubState()

    await act(async () => { await result.current.hub.handleDeleteEntry('e-1') })

    expect(entries.map((e) => e.id)).toEqual(['e-2'])
    expect([...posts]).toEqual(['old'])
  })

  it('keeps the post another layout shows by its title', async () => {
    keyboardPosts = [{ id: 'old', title: 'Mine' }]
    entries = [PUBLIC, { ...ENTRY, id: 'e-2' }]
    const { result } = await renderHubState()

    await act(async () => { await result.current.hub.handleDeleteEntry('e-1') })

    expect([...posts]).toEqual(['old'])
  })

  it('deletes the public post of the only layout', async () => {
    entries = [PUBLIC]
    const { result } = await renderHubState()

    await act(async () => { await result.current.hub.handleDeleteEntry('e-1') })

    expect([...posts]).toEqual([])
  })

  it.each([
    { kind: 'private', entry: PRIVATE },
    { kind: 'public', entry: PUBLIC },
  ])('keeps the $kind post for the other Analyze filter', async ({ entry }) => {
    entries = [entry, { ...entry, id: 'e-2', label: 'Other' }]
    const { result } = await renderFilterStore()

    await act(async () => { await result.current.deleteEntry('e-1') })

    expect(entries.map((e) => e.id)).toEqual(['e-2'])
    expect([...posts]).toEqual(['old'])
  })
})

describe('an Analyze filter whose delete fails', () => {
  it.each([
    { kind: 'private', entry: PRIVATE },
    { kind: 'public', entry: PUBLIC },
  ])('keeps its $kind post', async ({ entry }) => {
    entries = [entry]
    entryDeleteFails = true
    const { result } = await renderFilterStore()

    await act(async () => { await result.current.deleteEntry('e-1') })

    expect(entries).toEqual([entry])
    expect([...posts]).toEqual(['old'])
  })
})
