// SPDX-License-Identifier: GPL-2.0-or-later
// Records the goldens of the pipette-ui Data window: what its tree and pages
// show, and what they ask of the backend after each step, rendered in jsdom
// from the renderer's DataModal with a stand-in for the backend.
// Run from the repository root:
//   npx tsx scripts/port-goldens/pipette-ui-data.ts

import { writeFileSync } from 'node:fs'
import { registerHooks } from 'node:module'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import * as React from 'react'
import { createElement, type FunctionComponent } from 'react'
// @ts-expect-error jsdom ships no type declarations.
import { JSDOM } from 'jsdom'

// The renderer's .tsx files are compiled for the classic JSX runtime here.
Object.assign(globalThis, { React, __APP_VERSION__: '1.2.3', __BUILD_TIME__: '2026-01-01T00:00:00.000Z' })

const SCRIPT = fileURLToPath(import.meta.url)
const ROOT = resolve(SCRIPT, '../../..')
const FIXTURES = join(ROOT, 'src-tauri/crates/pipette-ui/tests/fixtures')

type Json = Record<string, unknown>

// The snapshot export takes the PDF worker's address as vite gives it.
registerHooks({
  load(url, context, nextLoad) {
    if (url.includes('?url') || url.endsWith('.png')) return { format: 'module', source: 'export default "asset"', shortCircuit: true }
    return nextLoad(url, context)
  },
})
type Step = [string, ...string[]]

/** What the stand-ins were asked to do, in order. */
let calls: unknown[] = []

interface Backend {
  stored: { uid: string; name: string }[]
  scan: Json | null
  favorites: Json[]
  saves: Json[]
  trash: Json[]
  trashError: string | null
  /** The keyboards with typing records here, their days, and another
   *  device's days. */
  typing: Json[]
  days: Json[]
  remoteDays: Json[]
  /** The keyboard a download brings. */
  downloads?: { uid: string; name: string }
  /** The answer of the next writing call. */
  answer: Json
}
let backend: Backend

function installDom(): void {
  const dom = new JSDOM('<!doctype html><html><body></body></html>', { pretendToBeVisual: true, url: 'http://localhost/' })
  const window = dom.window as unknown as Record<string, unknown>
  for (const name of [
    'window', 'document', 'navigator', 'Node', 'Element', 'HTMLElement', 'HTMLInputElement', 'HTMLButtonElement',
    'MutationObserver', 'DOMRect', 'Event', 'CustomEvent', 'KeyboardEvent', 'MouseEvent', 'FocusEvent',
    'getComputedStyle', 'requestAnimationFrame', 'cancelAnimationFrame',
  ]) {
    Object.defineProperty(globalThis, name, { value: name === 'window' ? dom.window : window[name], configurable: true, writable: true })
  }
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  const write = (name: string) => async (...args: unknown[]) => {
    calls.push([name, ...args])
    return backend.answer
  }
  const api: Json = {
    appConfigGetAll: async () => ({}),
    listStoredKeyboards: async () => backend.stored,
    typingAnalyticsListKeyboards: async () => backend.typing,
    typingAnalyticsListItemsLocal: async () => backend.days,
    typingAnalyticsListItemsForHash: async () => backend.remoteDays,
    typingAnalyticsListDeviceInfos: async () => ({ own: { machineHash: OWN }, remotes: [{ machineHash: CACHED }] }),
    typingAnalyticsListRemoteCloudHashes: async () => [CLOUD, CACHED],
    typingAnalyticsListRemoteCloudDays: async () => [],
    typingAnalyticsListLocalDeviceDays: async () => [],
    typingAnalyticsDeleteItems: write('typingDeleteDays'),
    typingAnalyticsDeleteAll: write('typingDeleteAll'),
    typingAnalyticsDeleteDeviceData: write('typingDeleteDevice'),
    typingAnalyticsExport: write('typingExport'),
    typingAnalyticsImport: write('typingImport'),
    syncScanRemote: async () => { calls.push(['scan']); return backend.scan },
    syncExecute: async (...args: unknown[]) => {
      calls.push(['syncExecute', ...args])
      if (backend.downloads) backend.stored = [...backend.stored, backend.downloads]
      return backend.answer
    },
    favoriteStoreList: async () => ({ success: true, entries: backend.favorites }),
    favoriteStoreRename: write('favoriteRename'),
    favoriteStoreDelete: write('favoriteDelete'),
    favoriteStoreExport: async (type: string, _protocol: number, id?: string) => {
      calls.push(['favoriteExport', type, ...(id === undefined ? [] : [id])])
      return backend.answer
    },
    favoriteStoreImport: write('favoriteImport'),
    snapshotStoreList: async () => ({ success: true, entries: backend.saves }),
    snapshotStoreDelete: write('saveDelete'),
    resetKeyboardData: write('resetKeyboard'),
    exportLocalData: write('exportData'),
    importLocalData: write('importData'),
    resetLocalTargets: write('resetLocal'),
  }
  const answer = async (): Promise<unknown> => ({ success: true, entries: [] })
  const vialAPI = new Proxy(api, {
    get: (target, name: string) => target[name] ?? (name.startsWith('on') || /On[A-Z]/.test(name) ? () => () => {} : answer),
  })
  Object.assign(dom.window as object, { vialAPI })
}

const OWN = 'ffffffff00000000'
const CACHED = 'aaaaaaaabbbbbbbb'
const CLOUD = 'cccccccc11111111'
const typingKeyboard = (uid: string, productName: string): Json => ({ uid, productName, vendorId: 1, productId: 2 })
const day = (date: string, keystrokes: number, activeMs: number): Json => ({ date, keystrokes, activeMs })
const days = [day('2026-04-14', 1234567, 7_384_000), day('2026-04-13', 42, 65_000), day('2026-04-01', 3, 800)]

const keyboards = [{ uid: 'b', name: 'beta' }, { uid: 'a', name: 'Alpha' }]
const scan = {
  keyboards: ['a', 'z', 'y'], typingKeyboards: [], keyboardNames: { z: 'Zulu', y: 'echo' },
  favorites: ['combo'], i18nPacks: [], themePacks: ['t1'], keyLabels: false, typingTestTexts: true,
  hasI18nData: true, hasThemesData: false,
  undecryptable: [{ fileId: 'u1', fileName: 'file_u1.enc', syncUnit: null }, { fileId: 'u2', fileName: 'x', syncUnit: 'favorites/macro' }],
}
const favorite = (id: string, label: string): Json => ({ id, label, savedAt: '2026-01-02T03:04:05', filename: `${id}.json` })
const save = (id: string, label: string, vilVersion?: number): Json => ({
  id, label, filename: `${id}.pipette`, savedAt: '2026-01-02T03:04:05', ...(vilVersion ? { vilVersion } : {}),
})
const trash = [
  { fileId: 'f1', originalName: 'one.enc', syncUnit: 'keyboards/a/settings', updatedAt: 0, expiresAt: 0, restorable: true },
  { fileId: 'f2', originalName: 'two.enc', syncUnit: null, updatedAt: 0, expiresAt: 0, restorable: false },
]

const BASE: Backend = {
  stored: keyboards, scan, favorites: [favorite('f1', 'First'), favorite('f2', '')],
  saves: [save('s1', 'Daily', 2), save('s2', 'Old')], trash, trashError: null, answer: { success: true },
  typing: [typingKeyboard('t2', 'zeta'), typingKeyboard('t1', 'Board'), typingKeyboard('t3', '')],
  days, remoteDays: days.slice(1),
}

interface Case { name: string; backend?: Partial<Backend>; sync?: boolean; steps: Step[] }

const open = (...ids: string[]): Step[] => ids.map((id): Step => ['click', id])
const favoritesPage = open('nav-local', 'nav-local-favorites', 'nav-fav-combo')
const savesPage = open('nav-local', 'nav-local-keyboards', 'nav-kb-a')
const typingPage = open('nav-local', 'nav-local-typing', 'nav-typing-t1')
const devicePage = open('nav-sync', 'nav-sync-typing', 'nav-sync-typing-t1', `nav-sync-typing-t1-${CACHED}`)
const check = (date: string): Step => ['check', `typing-row-${date}`]

const CASES: Case[] = [
  { name: 'tree', steps: open('nav-local', 'nav-local-keyboards', 'nav-local-favorites', 'nav-sync', 'nav-sync-keyboards') },
  { name: 'tree without keyboards or orphans', backend: { stored: [], scan: { ...scan, keyboards: [] } },
    steps: open('nav-local', 'nav-local-keyboards', 'nav-sync') },
  { name: 'tree without sync', sync: false, steps: open('nav-sync') },
  { name: 'favorites', backend: { answer: { success: true, imported: 1, skipped: 0 } }, steps: [...favoritesPage,
    ['click', 'data-modal-fav-delete-btn'], ['click', 'data-modal-fav-delete-cancel'],
    ['click', 'data-modal-fav-delete-btn'], ['click', 'data-modal-fav-delete-confirm'],
    ['click', 'data-modal-fav-export-entry-btn'], ['click', 'data-modal-fav-export-all-btn'],
    ['click', 'data-modal-fav-import-btn'],
    ['rename', 'data-modal-fav-entry-label', '  Renamed  '], ['rename', 'data-modal-fav-entry-label', '   '],
    ['rename', 'data-modal-fav-entry-label', 'First'], ['escape', 'data-modal-fav-entry-label', 'Other'],
  ] },
  { name: 'no favorites', backend: { favorites: [] }, steps: favoritesPage },
  { name: 'import partial', backend: { answer: { success: true, imported: 2, skipped: 1 } }, steps: [...favoritesPage, ['click', 'data-modal-fav-import-btn']] },
  { name: 'import all', backend: { answer: { success: true, imported: 3, skipped: 0 } }, steps: [...favoritesPage, ['click', 'data-modal-fav-import-btn']] },
  { name: 'import failed', backend: { answer: { success: false, error: 'bad file' } }, steps: [...favoritesPage, ['click', 'data-modal-fav-import-btn']] },
  { name: 'import cancelled', backend: { answer: { success: false, error: 'cancelled' } }, steps: [...favoritesPage, ['click', 'data-modal-fav-import-btn']] },
  { name: 'saves', steps: [...savesPage,
    ['click', 'layout-store-delete-btn'], ['click', 'layout-store-delete-cancel'],
    ['click', 'layout-store-delete-btn'], ['click', 'layout-store-delete-confirm'],
    ['click', 'kb-saves-delete-all'], ['click', 'kb-saves-delete-all-cancel'],
    ['click', 'kb-saves-delete-all'], ['click', 'kb-saves-delete-all-confirm'],
  ] },
  { name: 'delete all refused', backend: { answer: { success: false, error: 'sync.resetBusy' } },
    steps: [...savesPage, ['click', 'kb-saves-delete-all'], ['click', 'kb-saves-delete-all-confirm'], ['click', 'kb-saves-delete-all-cancel']] },
  { name: 'no saves', backend: { saves: [] }, steps: savesPage },
  { name: 'download a keyboard', backend: { downloads: { uid: 'z', name: 'Zulu' } },
    steps: open('nav-sync', 'nav-sync-keyboards', 'nav-sync-kb-z') },
  { name: 'download finds nothing', steps: open('nav-sync', 'nav-sync-keyboards', 'nav-sync-kb-z') },
  { name: 'cloud data', steps: [...open('nav-sync', 'nav-sync-cloud-data'),
    ['click', 'cloud-data-reset-favorites'], ['click', 'cloud-data-cancel-favorites'],
    ['click', 'cloud-data-reset-favorites'], ['click', 'cloud-data-confirm-favorites'],
    ['click', 'undecryptable-delete-u1'], ['click', 'undecryptable-delete-confirm-u1'],
  ] },
  { name: 'cloud reset refused', backend: { answer: { success: false, error: 'sync.resetBusy' } },
    steps: [...open('nav-sync', 'nav-sync-cloud-data'), ['click', 'cloud-data-reset-themePacks'], ['click', 'cloud-data-confirm-themePacks']] },
  { name: 'no cloud data', backend: { scan: null }, steps: open('nav-sync', 'nav-sync-cloud-data') },
  { name: 'trash', steps: [...open('nav-sync', 'nav-sync-trash'),
    ['click', 'trash-restore-f1'], ['click', 'trash-delete-f2'], ['click', 'trash-delete-cancel-f2'],
    ['click', 'trash-delete-f2'], ['click', 'trash-delete-confirm-f2'],
  ] },
  { name: 'trash skipped', backend: { answer: { success: true, skipped: ['f2'] } },
    steps: [...open('nav-sync', 'nav-sync-trash'), ['click', 'trash-delete-f2'], ['click', 'trash-delete-confirm-f2']] },
  { name: 'trash empty', backend: { trash: [] }, steps: open('nav-sync', 'nav-sync-trash') },
  { name: 'trash unreadable', backend: { trashError: 'sync.trashBusy' }, steps: open('nav-sync', 'nav-sync-trash') },
  { name: 'typing tree', steps: open('nav-local', 'nav-local-typing', 'nav-sync', 'nav-sync-typing',
    'nav-sync-typing-t1', 'nav-sync-typing-t1') },
  { name: 'typing tree without records', backend: { typing: [] }, steps: open('nav-local', 'nav-local-typing', 'nav-sync') },
  { name: 'typing days', steps: [...typingPage,
    check('2026-04-14'), check('2026-04-01'), ['click', 'typing-delete-selected'], ['click', 'typing-delete-selected-cancel'],
    ['click', 'typing-delete-selected'], ['click', 'typing-delete-selected-confirm'],
    ['click', 'typing-delete-all'], ['click', 'typing-delete-all-cancel'],
    ['click', 'typing-delete-all'], ['click', 'typing-delete-all-confirm'],
    ['click', 'typing-select-all'], ['click', 'typing-select-all'],
  ] },
  { name: 'typing delete refused', backend: { answer: { success: false, error: 'sync.deleteBusy' } },
    steps: [...typingPage, ['click', 'typing-delete-all'], ['click', 'typing-delete-all-confirm'], ['click', 'typing-delete-all-cancel']] },
  { name: 'no typing days', backend: { days: [] }, steps: typingPage },
  { name: 'typing export', backend: { answer: { success: true, written: 2, cancelled: false } },
    steps: [...typingPage, check('2026-04-13'), check('2026-04-14'), ['click', 'typing-export'], ['click', 'typing-import-status-dismiss']] },
  { name: 'typing export cancelled', backend: { answer: { success: true, written: 0, cancelled: true } },
    steps: [...typingPage, ['click', 'typing-select-all'], ['click', 'typing-export']] },
  { name: 'typing import', backend: { answer: { success: true, cancelled: false, result: { imported: 2, rejections: [
    { fileName: 'a', reason: 'invalid-filename' }, { fileName: 'b', reason: 'read-error' }, { fileName: 'c', reason: 'invalid-filename' },
  ] } } }, steps: [...typingPage, ['click', 'typing-import'], ['click', 'typing-import-status-dismiss']] },
  { name: 'typing import nothing', backend: { answer: { success: true, cancelled: false, result: { imported: 0, rejections: [] } } },
    steps: [...typingPage, ['click', 'typing-import']] },
  { name: 'typing import cancelled', backend: { answer: { success: true, cancelled: true, result: { imported: 0, rejections: [] } } },
    steps: [...typingPage, ['click', 'typing-import']] },
  { name: 'typing import refused', backend: { answer: { success: false, error: 'sync.importBusy' } },
    steps: [...typingPage, ['click', 'typing-import']] },
  { name: 'typing of another device', steps: [...devicePage,
    check('2026-04-13'), ['click', 'typing-delete-selected'], ['click', 'typing-delete-selected-confirm'],
    ['click', 'typing-delete-all'], ['click', 'typing-delete-all-confirm'],
  ] },
  { name: 'application', steps: [...open('nav-local', 'nav-local-application'),
    ['click', 'local-data-export'], ['click', 'local-data-import'],
    ['click', 'app-reset-btn'], ['click', 'app-reset-cancel'], ['click', 'app-reset-btn'], ['click', 'app-reset-confirm'],
  ] },
  { name: 'application failures', backend: { answer: { success: false, error: 'sync.resetBusy' } },
    steps: [...open('nav-local', 'nav-local-application'), ['click', 'local-data-import'],
      ['click', 'app-reset-btn'], ['click', 'app-reset-confirm'], ['click', 'app-reset-cancel']] },
  { name: 'import data cancelled', backend: { answer: { success: true, cancelled: true } },
    steps: [...open('nav-local', 'nav-local-application'), ['click', 'local-data-import']] },
]

async function main(): Promise<void> {
  installDom()
  const { render, fireEvent, cleanup, act } = await import('@testing-library/react')
  await import('../../src/renderer/i18n')
  const { AppConfigProvider } = await import('../../src/renderer/hooks/useAppConfig')
  const { DataModal } = await import('../../src/renderer/components/data-modal/DataModal')
  const { resetDataNavCache } = await import('../../src/renderer/components/data-modal/useDataNavTree')

  const flush = async (): Promise<void> => {
    for (let i = 0; i < 6; i++) await act(async () => { await new Promise((r) => setTimeout(r, 0)) })
  }

  /** The shown elements with a test id, in the window's order. */
  function read(root: Element): [string, Json][] {
    return Array.from(root.querySelectorAll<HTMLElement>('[data-testid]'), (el): [string, Json] => {
      const state: Json = {}
      if (el.hasAttribute('disabled')) state.disabled = true
      if (el.tagName === 'INPUT') state.value = (el as HTMLInputElement).value
      else if (!el.querySelector('[data-testid]')) state.text = el.textContent
      return [el.dataset.testid!, state]
    })
  }

  async function record(spec: Case): Promise<unknown> {
    resetDataNavCache()
    calls = []
    backend = { ...BASE, ...spec.backend }
    const enabled = spec.sync ?? true
    const reply = (name: string) => async (...args: unknown[]) => {
      calls.push([name, ...args])
      return backend.answer
    }
    const sync = {
      authStatus: { authenticated: enabled }, hasPassword: enabled,
      resetSyncTargets: reply('resetSync'), deleteFiles: reply('deleteFiles'),
      restoreTrash: reply('restoreTrash'), deleteTrash: reply('deleteTrash'),
      listTrash: async () => {
        calls.push(['listTrash'])
        return backend.trashError ? { success: false, error: backend.trashError } : { success: true, files: backend.trash }
      },
      resetAfterAppSettings: async () => { calls.push(['resetAfterAppSettings']) },
    }
    const Modal = DataModal as unknown as FunctionComponent<Json>
    const result = render(createElement(AppConfigProvider, null, createElement(Modal, {
      sync, onClose: () => { calls.push(['close']) }, hubEnabled: false, hubAuthenticated: false, hubPosts: [],
      onHubRename: async () => {}, onHubDelete: async () => {},
    })))
    await flush()
    const root = () => result.getByTestId('data-modal')
    const shot = (step: Step | null) => ({ step, calls: calls.splice(0), shown: read(root()) })
    const steps: unknown[] = [shot(null)]
    for (const step of spec.steps) {
      const [kind, id, text] = step
      const target = result.getAllByTestId(id)[0]
      // A day's box is inside its row.
      fireEvent.click(kind === 'check' ? target.querySelector('input')! : target)
      if (kind !== 'click' && kind !== 'check') {
        const input = result.getByTestId('data-modal-fav-rename-input')
        fireEvent.change(input, { target: { value: text } })
        fireEvent.keyDown(input, { key: kind === 'escape' ? 'Escape' : 'Enter' })
      }
      await flush()
      steps.push(shot(step))
    }
    cleanup()
    return { name: spec.name, backend: { ...BASE, ...spec.backend }, sync: enabled, steps }
  }

  const cases: unknown[] = []
  for (const spec of CASES) cases.push(await record(spec))
  writeFileSync(join(FIXTURES, 'data.json'), `${JSON.stringify(cases)}\n`)
}

await main()
