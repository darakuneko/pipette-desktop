// SPDX-License-Identifier: GPL-2.0-or-later
// Records the goldens of the pipette-ui settings dialog: what the Tools and
// Data tabs show, and what they write or call after each step, rendered in
// jsdom from the renderer's components with a stand-in for sync and config.
// Run from the repository root:
//   npx tsx scripts/port-goldens/pipette-ui-settings.ts

import { writeFileSync } from 'node:fs'
import { registerHooks } from 'node:module'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import * as React from 'react'
import { createElement, type FunctionComponent } from 'react'
// @ts-expect-error jsdom ships no type declarations.
import { JSDOM } from 'jsdom'

// The renderer's .tsx files are compiled for the classic JSX runtime here.
// And the build's constants are set as vite sets them.
Object.assign(globalThis, { React, __BUILD_TIME__: '2026-01-01T00:00:00.000Z', __APP_VERSION__: '0.0.0' })

const SCRIPT = fileURLToPath(import.meta.url)
const ROOT = resolve(SCRIPT, '../../..')
const FIXTURES = join(ROOT, 'src-tauri/crates/pipette-ui/tests/fixtures')

type Json = Record<string, unknown>

// The About tab imports the app's icon, which Node cannot load.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.png')) return { format: 'module', source: 'export default "icon"', shortCircuit: true }
    return nextLoad(url, context)
  },
})

/** What the stand-ins were asked to do, in order. */
let calls: unknown[] = []
/** The answers of the backend that a scenario changes. */
const LISTENING = {
  listening: true, clients: 2, endpoint: '/run/mcp.sock', error: null as string | null,
  sidecarPath: '/usr/bin/pipette-mcp' as string | null, userData: '/home/u/.config/pipette',
  sidecarOutdated: false, canInstallSidecar: false,
}
let backend = {
  config: {} as Json, change: { kind: 'none' } as unknown, lock: null as unknown, formatRequired: false,
  mcp: LISTENING as unknown, install: null as unknown,
}

function installDom(): void {
  const dom = new JSDOM('<!doctype html><html><body></body></html>', { pretendToBeVisual: true, url: 'http://localhost/' })
  const window = dom.window as unknown as Record<string, unknown>
  for (const name of [
    'window', 'document', 'navigator', 'Node', 'Element', 'HTMLElement', 'HTMLInputElement', 'HTMLButtonElement',
    'MutationObserver', 'DOMRect', 'Event', 'KeyboardEvent', 'MouseEvent', 'getComputedStyle',
    'requestAnimationFrame', 'cancelAnimationFrame',
  ]) {
    Object.defineProperty(globalThis, name, { value: name === 'window' ? dom.window : window[name], configurable: true, writable: true })
  }
  class Observer {
    observe(): void {}
    disconnect(): void {}
    unobserve(): void {}
  }
  Object.assign(globalThis, { ResizeObserver: Observer, IS_REACT_ACT_ENVIRONMENT: true })
  const answer = async (): Promise<unknown> => ({ success: true, entries: [] })
  const action = (name: string) => async (...args: unknown[]) => {
    calls.push([name, ...args])
    return { success: true }
  }
  const api: Json = {
    appConfigGetAll: async () => backend.config,
    appConfigSet: async (key: string, value: unknown) => { calls.push(['set', key, value]) },
    appConfigLogDir: async () => '/logs',
    syncPasswordChangeStatus: async () => backend.change,
    syncPasswordChangeLockStatus: async () => backend.lock,
    syncPasswordChangeResume: action('resume'),
    syncPasswordChangeRevert: action('revert'),
    syncPasswordChangeAbandon: action('abandon'),
    syncPasswordChangeReleaseLocks: action('releaseLocks'),
    syncPasswordChangeDeleteUndecryptable: action('deleteUndecryptable'),
    syncFormatStatus: async () => ({ updateRequired: backend.formatRequired }),
    syncOnFormatStatus: () => () => {},
    mcpStatus: async () => backend.mcp,
    mcpInstallSidecar: async () => { calls.push(['installSidecar']); return backend.install },
    keyLabelStoreList: async () => ({ success: true, data: [
      { id: 'qwerty', name: 'QWERTY' }, { id: 'abc', name: 'Colemak mine' },
    ] }),
  }
  const vialAPI = new Proxy(api, {
    get: (target, name: string) => target[name] ?? (name.startsWith('on') || /On[A-Z]/.test(name) ? () => () => {} : answer),
  })
  Object.assign(dom.window as object, { ResizeObserver: Observer, vialAPI })
}

async function main(): Promise<void> {
  installDom()
  const { render, fireEvent, cleanup, act } = await import('@testing-library/react')
  await import('../../src/renderer/i18n')
  const { AppConfigProvider } = await import('../../src/renderer/hooks/useAppConfig')
  const { SettingsModal } = await import('../../src/renderer/components/settings-modal/SettingsModal')

  const flush = async (): Promise<void> => {
    for (let i = 0; i < 4; i++) await act(async () => { await new Promise((r) => setTimeout(r, 0)) })
  }

  /** Every element with a test id: its state, and its text when it holds no
   *  other such element. */
  function read(root: Element): Json {
    const found: Json = {}
    for (const el of Array.from(root.querySelectorAll<HTMLElement>('[data-testid]'))) {
      const state: Json = {}
      if (el.hasAttribute('disabled')) state.disabled = true
      const checked = el.getAttribute('aria-checked')
      if (checked !== null) state.checked = checked === 'true'
      if (el.tagName === 'INPUT' || el.tagName === 'SELECT') state.value = (el as HTMLInputElement).value
      else if (!el.querySelector('[data-testid]')) state.text = el.textContent
      found[el.dataset.testid!] = state
    }
    return found
  }

  // ---------- The Data tab ----------

  interface Sync {
    authenticated?: boolean
    passwordStatus?: string
    checkingRemotePassword?: boolean
    hasRemotePassword?: boolean | null
    syncUnavailable?: boolean
    syncStatus?: string
    progress?: Json | null
    lastSyncResult?: Json | null
    syncReadinessReason?: string | null
    autoSync?: boolean
  }

  type Step = [string, ...(string | number)[]]
  interface DataCase {
    name: string
    sync: Sync
    hubEnabled?: boolean
    hubAuthenticated?: boolean
    change?: unknown
    lock?: unknown
    formatRequired?: boolean
    /** The answer of the next password call. */
    answer?: Json
    steps?: Step[]
  }

  const set = { authenticated: true, passwordStatus: 'readable', hasRemotePassword: true }
  const none = { authenticated: true, passwordStatus: 'noPasswordFile', hasRemotePassword: false }
  const inProgress = {
    kind: 'inProgress', target: 'new', step: 'reencrypting', startedAt: 0, lockLost: true,
    undecryptable: [{ id: 'f1', name: 'keyboards_x.enc' }],
  }
  const DATA: DataCase[] = [
    { name: 'signed out', sync: { syncReadinessReason: 'unauthenticated' } },
    { name: 'signed out with hub', sync: {}, hubAuthenticated: true },
    { name: 'no password', sync: { ...none, syncReadinessReason: 'noPasswordFile' } },
    { name: 'password elsewhere', sync: { ...none, hasRemotePassword: true } },
    { name: 'checking', sync: { ...none, checkingRemotePassword: true } },
    { name: 'keystore', sync: { ...none, passwordStatus: 'keystoreUnavailable' } },
    { name: 'unreadable', sync: { ...none, passwordStatus: 'decryptFailed' }, steps: [['click', 'sync-password-status-retry-btn']] },
    { name: 'unavailable', sync: { ...set, syncUnavailable: true }, steps: [['click', 'sync-retry-btn']] },
    { name: 'synced', sync: { ...set, syncStatus: 'synced', lastSyncResult: { status: 'success', timestamp: 0 } } },
    { name: 'syncing', sync: { ...set, syncStatus: 'syncing', progress: { status: 'syncing', current: 1, total: 4, syncUnit: 'favorites/combo' } } },
    { name: 'failed', sync: { ...set, syncStatus: 'error', lastSyncResult: { status: 'error', message: 'sync.passwordMismatch', timestamp: 0 } } },
    { name: 'partial', sync: { ...set, syncStatus: 'partial', lastSyncResult: { status: 'partial', message: 'Some failed', failedUnits: ['a', 'b'], timestamp: 0 } } },
    { name: 'auto off', sync: { ...set, autoSync: false }, steps: [['click', 'sync-auto-on']] },
    { name: 'auto on', sync: { ...set, autoSync: true }, steps: [['click', 'sync-auto-off']] },
    { name: 'auto on without password', sync: { ...none, autoSync: true } },
    { name: 'auto off without password', sync: { ...none, autoSync: false } },
    { name: 'sync now', sync: set, steps: [['click', 'sync-now']] },
    { name: 'set weak', sync: none, steps: [['type', 'weak'], ['click', 'sync-password-save']] },
    { name: 'set strong', sync: none, steps: [['type', 'strong-pass'], ['click', 'sync-password-save']] },
    { name: 'set refused', sync: none, answer: { success: false, error: 'sync.changePasswordError.keystoreUnavailable', reason: 'keystoreUnavailable' },
      steps: [['type', 'strong-pass'], ['click', 'sync-password-save']] },
    { name: 'set failed', sync: none, answer: { success: false }, steps: [['type', 'strong-pass'], ['click', 'sync-password-save']] },
    { name: 'set busy', sync: none, answer: { success: false, error: 'boom', reason: 'syncBusy' }, steps: [['type', 'strong-pass'], ['click', 'sync-password-save']] },
    { name: 'change', sync: set, steps: [['click', 'sync-password-change-btn'], ['type', 'weak'], ['type', ''], ['type', 'strong-pass'], ['click', 'sync-password-save']] },
    { name: 'change cancelled', sync: set, steps: [['click', 'sync-password-change-btn'], ['type', 'weak'], ['click', 'sync-password-reset-cancel'], ['click', 'sync-password-change-btn']] },
    { name: 'change mismatch', sync: set, answer: { success: false, error: 'sync.passwordMismatch' },
      steps: [['click', 'sync-password-change-btn'], ['type', 'strong-pass'], ['click', 'sync-password-save'], ['click', 'sync-password-reset-cancel']] },
    { name: 'reenter', sync: { ...set, lastSyncResult: { status: 'error', message: 'sync.passwordMismatch', timestamp: 0 }, syncStatus: 'error' },
      steps: [['click', 'sync-password-reenter-btn'], ['type', 'weak'], ['click', 'sync-password-save']] },
    { name: 'sign out', sync: set, hubEnabled: true, hubAuthenticated: true,
      steps: [['click', 'sync-sign-out'], ['click', 'sync-sign-out-cancel'], ['click', 'sync-sign-out'], ['click', 'sync-sign-out-confirm']] },
    { name: 'sign out busy', sync: set, answer: { success: false, reason: 'syncBusy' }, steps: [['click', 'sync-sign-out'], ['click', 'sync-sign-out-confirm']] },
    { name: 'sign out refused', sync: set, answer: { success: false, error: 'sync.signOutPasswordChanging' }, steps: [['click', 'sync-sign-out'], ['click', 'sync-sign-out-confirm']] },
    { name: 'sign in busy', sync: {}, answer: { success: false, reason: 'syncBusy' }, steps: [['click', 'sync-sign-in']] },
    { name: 'sign in failed', sync: {}, answer: { success: false, error: 'No browser' }, steps: [['click', 'sync-sign-in']] },
    { name: 'changing', sync: set, change: inProgress, steps: [
      ['click', 'sync-password-change-resume'], ['click', 'sync-password-change-revert'],
      ['click', 'sync-password-change-file-delete-f1'], ['click', 'sync-password-change-file-cancel-f1'],
      ['click', 'sync-password-change-file-delete-f1'], ['click', 'sync-password-change-file-confirm-f1'],
      ['click', 'sync-password-change-abandon'], ['click', 'sync-password-change-abandon-cancel'],
      ['click', 'sync-password-change-abandon'], ['click', 'sync-password-change-abandon-confirm'],
    ] },
    { name: 'turned around', sync: set, change: { kind: 'inProgress', target: 'old', step: 'committing', startedAt: 0 } },
    { name: 'keys unavailable', sync: set, change: { kind: 'keysUnavailable', reason: 'noPasswordFile', target: 'new', step: 'locking', startedAt: 0 } },
    { name: 'invalid state', sync: set, change: { kind: 'invalid' } },
    { name: 'locked by another', sync: set, lock: { startedAt: '2026-01-02T03:04:05Z', ownMachine: false }, steps: [
      ['click', 'sync-password-change-release'], ['click', 'sync-password-change-release-cancel'],
      ['click', 'sync-password-change-release'], ['click', 'sync-password-change-release-confirm'],
    ] },
    { name: 'own lock', sync: set, lock: { startedAt: null, ownMachine: true } },
    { name: 'lock hidden by a newer format', sync: set, lock: { startedAt: null, ownMachine: true }, formatRequired: true },
  ]

  async function recordData(spec: DataCase): Promise<unknown> {
    calls = []
    backend = { config: {}, change: spec.change ?? { kind: 'none' }, lock: spec.lock ?? null,
      formatRequired: spec.formatRequired ?? false, mcp: LISTENING, install: null }
    const s = spec.sync
    let authenticated = s.authenticated ?? false
    let autoSync = s.autoSync ?? false
    let passwordStatus = s.passwordStatus ?? 'noPasswordFile'
    const reply = (name: string) => async (...args: unknown[]) => {
      calls.push([name, ...args])
      return spec.answer ?? { success: true }
    }
    const sync = (): Json => ({
      config: { autoSync },
      authStatus: { authenticated },
      passwordStatus,
      hasPassword: passwordStatus === 'readable',
      hasPendingChanges: false,
      progress: s.progress ?? null,
      lastSyncResult: s.lastSyncResult ?? null,
      syncStatus: s.syncStatus ?? 'none',
      loading: false,
      hasRemotePassword: s.hasRemotePassword ?? null,
      checkingRemotePassword: s.checkingRemotePassword ?? false,
      syncUnavailable: s.syncUnavailable ?? false,
      syncReadinessReason: s.syncReadinessReason ?? null,
      retryRemoteCheck: () => { calls.push(['retryRemoteCheck']) },
      startAuth: async () => {
        calls.push(['signIn'])
        if (spec.answer) {
          const { SyncAuthStartError } = await import('../../src/renderer/hooks/useSync')
          throw new SyncAuthStartError((spec.answer.error as string) ?? 'Auth failed', spec.answer.reason as never)
        }
      },
      signOut: reply('signOut'),
      setConfig: (patch: Json) => { calls.push(['setConfig', patch]); if ('autoSync' in patch) autoSync = patch.autoSync as boolean },
      setPassword: reply('setPassword'),
      changePassword: reply('changePassword'),
      replacePassword: reply('replacePassword'),
      resetSyncTargets: reply('reset'),
      validatePassword: async (password: string) =>
        password.startsWith('strong') ? { score: 4, feedback: [] } : { score: 1, feedback: ['Too short', 'Add words'] },
      syncNow: async (direction: string, scope: unknown) => { calls.push(['syncNow', direction, scope]); return { success: true } },
      refreshStatus: async () => {},
      resetAfterAppSettings: async () => {},
      refreshPasswordStatus: async () => { calls.push(['refreshPasswordStatus']) },
    })
    const Modal = SettingsModal as unknown as FunctionComponent<Json>
    const element = () => createElement(AppConfigProvider, null, createElement(Modal, {
      sync: sync(), theme: 'system', defaultLayout: 'qwerty', defaultAutoAdvance: true, defaultLayerPanelOpen: true,
      defaultBasicViewType: 'ansi', defaultSplitKeyMode: 'split', defaultQuickSelect: false, autoLockTime: 10,
      maxKeymapHistory: 100, onClose: () => { calls.push(['close']) }, connectedKeyboardUid: 'uid1',
      hubEnabled: spec.hubEnabled ?? false, hubAuthenticated: spec.hubAuthenticated ?? false, hubDisplayName: 'me',
      onHubEnabledChange: (on: boolean) => { calls.push(['hubEnabled', on]) },
      onHubDisplayNameChange: async () => ({ success: true }),
      onThemeChange: () => {}, onDefaultLayoutChange: () => {}, onDefaultAutoAdvanceChange: () => {},
      onDefaultLayerPanelOpenChange: () => {}, onDefaultBasicViewTypeChange: () => {},
      onDefaultSplitKeyModeChange: () => {}, onDefaultQuickSelectChange: () => {}, onAutoLockTimeChange: () => {},
      onMaxKeymapHistoryChange: () => {},
    }))
    const result = render(element())
    await flush()
    fireEvent.click(result.getByTestId('settings-tab-data'))
    await flush()
    const root = () => result.getByTestId('settings-modal')
    const shot = (step: Step | null) => ({ step, calls: calls.splice(0), shown: read(root()) })
    const steps: unknown[] = [shot(null)]
    for (const step of spec.steps ?? []) {
      const [name, arg] = step
      if (name === 'click') fireEvent.click(result.getByTestId(String(arg)))
      else fireEvent.change(result.getByTestId('sync-password-input'), { target: { value: String(arg) } })
      await flush()
      result.rerender(element())
      await flush()
      steps.push(shot(step))
    }
    cleanup()
    return {
      name: spec.name, sync: spec.sync, hubEnabled: spec.hubEnabled ?? false,
      hubAuthenticated: spec.hubAuthenticated ?? false, change: spec.change ?? { kind: 'none' },
      lock: spec.lock ?? null, formatRequired: spec.formatRequired ?? false, answer: spec.answer ?? null, steps,
    }
  }

  // ---------- The Tools tab ----------

  interface ToolsCase {
    name: string; config: Json; defaultLayout?: string; steps?: Step[]; mcp?: unknown; install?: unknown
  }
  const TOOLS: ToolsCase[] = [
    { name: 'defaults', config: {}, steps: [
      ['click', 'settings-auto-launch-toggle'], ['click', 'settings-tray-resident-toggle'],
      ['click', 'settings-restore-last-session-toggle'], ['click', 'settings-debug-mode-toggle'],
      ['click', 'settings-mcp-toggle'], ['click', 'settings-default-split-key-mode-toggle'],
    ] },
    { name: 'tray on', config: { trayResident: true, startInTray: true }, steps: [['click', 'settings-tray-resident-toggle']] },
    { name: 'start in tray', config: { trayResident: true }, steps: [['click', 'settings-start-in-tray-toggle']] },
    { name: 'debug', config: { debugMode: true } },
    { name: 'mcp', config: { mcpEnabled: true }, steps: [['click', 'settings-mcp-auto-approve-toggle'], ['click', 'settings-mcp-toggle']] },
    { name: 'zoom', config: { zoomFactor: 100 }, steps: [
      ['zoom', '150'], ['zoom', '150'], ['zoom', ''], ['zoom', '49'], ['zoom', '1000'], ['zoom', '120.5'], ['zoom', 'abc'],
    ] },
    { name: 'orphaned layout', config: {}, defaultLayout: 'gone' },
    { name: 'mcp install first', config: { mcpEnabled: true },
      mcp: { ...LISTENING, sidecarPath: null, canInstallSidecar: true },
      install: { success: true, path: '/home/u/.local/bin/pipette-mcp', error: null },
      steps: [['click', 'settings-mcp-install']] },
    { name: 'mcp install failed', config: { mcpEnabled: true },
      mcp: { ...LISTENING, sidecarOutdated: true, canInstallSidecar: true },
      install: { success: false, path: null, error: 'denied' }, steps: [['click', 'settings-mcp-install']] },
    { name: 'mcp sidecar missing', config: { mcpEnabled: true }, mcp: { ...LISTENING, sidecarPath: null, listening: false, error: 'in use' } },
  ]

  async function recordTools(spec: ToolsCase): Promise<unknown> {
    calls = []
    backend = { config: spec.config, change: { kind: 'none' }, lock: null, formatRequired: false,
      mcp: spec.mcp ?? LISTENING, install: spec.install ?? null }
    const Modal = SettingsModal as unknown as FunctionComponent<Json>
    const sync = {
      config: { autoSync: false }, authStatus: { authenticated: false }, passwordStatus: 'noPasswordFile',
      hasPassword: false, progress: null, lastSyncResult: null, syncStatus: 'none', hasRemotePassword: null,
      checkingRemotePassword: false, syncUnavailable: false, syncReadinessReason: null,
    }
    const write = (key: string) => (value: unknown) => { calls.push(['set', key, value]) }
    const result = render(createElement(AppConfigProvider, null, createElement(Modal, {
      sync, theme: 'system', defaultLayout: spec.defaultLayout ?? 'qwerty', defaultAutoAdvance: true,
      defaultLayerPanelOpen: true, defaultBasicViewType: 'ansi', defaultSplitKeyMode: 'split',
      defaultQuickSelect: false, autoLockTime: 10, maxKeymapHistory: 100, onClose: () => {},
      hubEnabled: false, hubAuthenticated: false, hubDisplayName: null, onHubEnabledChange: () => {},
      onHubDisplayNameChange: async () => ({ success: true }), onThemeChange: () => {},
      onDefaultLayoutChange: write('defaultKeyboardLayout'), onDefaultAutoAdvanceChange: write('defaultAutoAdvance'),
      onDefaultLayerPanelOpenChange: write('defaultLayerPanelOpen'),
      onDefaultBasicViewTypeChange: write('defaultBasicViewType'),
      onDefaultSplitKeyModeChange: write('defaultSplitKeyMode'),
      onDefaultQuickSelectChange: write('defaultQuickSelect'), onAutoLockTimeChange: write('autoLockTime'),
      onMaxKeymapHistoryChange: write('maxKeymapHistory'),
    })))
    await flush()
    const root = () => result.getByTestId('settings-modal')
    const shot = (step: Step | null) => ({ step, calls: calls.splice(0), shown: read(root()) })
    const steps: unknown[] = [shot(null)]
    for (const step of spec.steps ?? []) {
      const [name, arg] = step
      if (name === 'click') {
        fireEvent.click(result.getByTestId(String(arg)))
      } else {
        const input = result.getByTestId('settings-zoom-factor-input')
        fireEvent.change(input, { target: { value: String(arg) } })
        fireEvent.blur(input)
      }
      await flush()
      steps.push(shot(step))
    }
    cleanup()
    return {
      name: spec.name, config: spec.config, defaultLayout: spec.defaultLayout ?? 'qwerty',
      mcp: spec.mcp ?? LISTENING, install: spec.install ?? null, steps,
    }
  }

  const data: unknown[] = []
  for (const spec of DATA) data.push(await recordData(spec))
  const tools: unknown[] = []
  for (const spec of TOOLS) tools.push(await recordTools(spec))
  writeFileSync(join(FIXTURES, 'settings.json'), `${JSON.stringify({ data, tools })}\n`)
}

await main()
