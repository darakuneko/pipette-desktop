// SPDX-License-Identifier: GPL-2.0-or-later
// Records the goldens of the pipette-ui Notification and About tabs and the
// notice and update windows: which notices are shown and remembered, and
// what each shows, rendered in jsdom from the renderer's components.
// Run from the repository root:
//   npx tsx scripts/port-goldens/pipette-ui-notices.ts

import { writeFileSync } from 'node:fs'
import { registerHooks } from 'node:module'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import * as React from 'react'
import { createElement, type FunctionComponent } from 'react'
// @ts-expect-error jsdom ships no type declarations.
import { JSDOM } from 'jsdom'

// Dates are written in UTC, which the Rust side's tests take them in.
process.env.TZ = 'UTC'
// The renderer's .tsx files are compiled for the classic JSX runtime here,
// and the build's constants are set as vite sets them.
Object.assign(globalThis, { React, __BUILD_TIME__: '2026-01-01T00:00:00.000Z', __APP_VERSION__: '1.2.3' })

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

const notice = (title: string, publishedAt: string, type = 'info'): Json => ({
  title, body: `Body of ${title}.\n\nSecond paragraph.`, type, publishedAt,
})

const NOTICES = [
  notice('March', '2026-03-05T12:00:00Z', 'update'),
  notice('January', '2026-01-09T23:30:00Z'),
  notice('May', '2026-05-01T00:00:00+09:00', 'maintenance'),
  notice('Odd', '2026-02-14T08:00:00Z', 'something-new'),
  notice('April', '2026-04-20T10:00:00.000Z', 'feature'),
]

let calls: unknown[] = []
let backend = { notices: NOTICES as Json[], check: null as unknown, config: {} as Json }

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
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  const api: Json = {
    appConfigGetAll: async () => backend.config,
    appConfigSet: async (key: string, value: unknown) => { calls.push(['set', key, value]) },
    notificationFetch: async () => ({ success: true, notifications: backend.notices }),
    updateCheck: async () => backend.check,
    updateInstall: async () => ({ status: 'failed', code: 'unknown' }),
    openExternal: async (url: string) => { calls.push(['openExternal', url]) },
  }
  const answer = async (): Promise<unknown> => ({ success: true })
  const vialAPI = new Proxy(api, {
    get: (target, name: string) => target[name] ?? (name.startsWith('on') || /On[A-Z]/.test(name) ? () => () => {} : answer),
  })
  Object.assign(dom.window as object, { vialAPI })
}

async function main(): Promise<void> {
  installDom()
  const { render, fireEvent, cleanup, act } = await import('@testing-library/react')
  await import('../../src/renderer/i18n')
  const { AppConfigProvider, useAppConfig } = await import('../../src/renderer/hooks/useAppConfig')
  const { useStartupNotification } = await import('../../src/renderer/hooks/useStartupNotification')
  const { NotificationModal } = await import('../../src/renderer/components/NotificationModal')
  const { useSettingsSync } = await import('../../src/renderer/components/settings-modal/useSettingsSync')
  const { SettingsNotificationTab } = await import('../../src/renderer/components/settings-modal/SettingsNotificationTab')
  const { AboutTabContent } = await import('../../src/renderer/components/AboutTabContent')
  const { UpdateAvailableModal } = await import('../../src/renderer/components/UpdateAvailableModal')
  const { LEGAL_SECTIONS } = await import('../../src/renderer/components/legal-content')

  const flush = async (): Promise<void> => {
    for (let i = 0; i < 4; i++) await act(async () => { await new Promise((r) => setTimeout(r, 0)) })
  }
  const texts = (nodes: NodeListOf<Element> | Element[]): (string | null)[] => Array.from(nodes, (el) => el.textContent)

  /** The notices of a list, as title, type, body and date. */
  const items = (root: ParentNode, selector: string): unknown[] =>
    Array.from(root.querySelectorAll(selector), (el) => {
      const spans = el.querySelectorAll('span')
      const paragraphs = el.querySelectorAll('p, time')
      return {
        title: spans[0].textContent, kind: spans[1].textContent,
        body: paragraphs[0].textContent, date: paragraphs[1].textContent,
      }
    })

  // ---------- The Notification tab ----------

  async function recordTab(notices: Json[]): Promise<unknown> {
    backend = { notices, check: null, config: {} }
    function Tab(): React.ReactElement {
      const state = useSettingsSync({
        sync: { authStatus: { authenticated: false }, config: {} } as never,
        hubEnabled: false, onHubEnabledChange: () => {}, activeTab: 'notification',
      })
      return createElement(SettingsNotificationTab, {
        recentNotifications: state.recentNotifications, notificationLoading: state.notificationLoading,
      })
    }
    const result = render(createElement(Tab))
    await flush()
    const root = result.getByTestId('notification-tab-content')
    const shown = { empty: result.queryByTestId('notification-empty')?.textContent ?? null, items: items(root, 'li') }
    cleanup()
    return { notices, shown }
  }

  // ---------- The startup notice window ----------

  async function recordStartup(lastSeen: string | null, notices: Json[]): Promise<unknown> {
    calls = []
    backend = { notices, check: null, config: lastSeen === null ? {} : { lastNotificationSeen: lastSeen } }
    function Startup(): React.ReactElement | null {
      const state = useStartupNotification()
      const config = useAppConfig()
      if (config.loading || !state.visible) return null
      return createElement(NotificationModal, { notifications: state.notifications, onClose: state.dismiss })
    }
    const result = render(createElement(AppConfigProvider, null, createElement(Startup)))
    await flush()
    const backdrop = result.queryByTestId('notification-modal-backdrop')
    const shown = backdrop
      ? { title: backdrop.querySelector('h3')?.textContent, items: items(backdrop, '.rounded-md') }
      : null
    calls = []
    if (backdrop) fireEvent.click(result.getByTestId('notification-modal-close'))
    await flush()
    cleanup()
    return { lastSeen, notices, shown, onClose: calls }
  }

  // ---------- The About tab ----------

  async function recordAbout(check: unknown): Promise<unknown> {
    backend = { notices: [], check, config: {} }
    const result = render(createElement(AboutTabContent))
    const before = {
      name: result.getByTestId('about-app-name').textContent,
      version: result.getByTestId('about-app-version').textContent,
      license: result.getByTestId('about-license').textContent,
      check: result.getByTestId('about-update-check').textContent,
    }
    fireEvent.click(result.getByTestId('about-update-check'))
    await flush()
    const after = {
      result: result.queryByTestId('about-update-result')?.textContent ?? null,
      open: result.queryByTestId('about-update-open')?.textContent ?? null,
    }
    cleanup()
    return { check, before, after }
  }

  // ---------- The update window ----------

  function recordUpdate(prompt: Json, canSkip: boolean): unknown {
    calls = []
    const Modal = UpdateAvailableModal as unknown as FunctionComponent<Json>
    const result = render(createElement(Modal, {
      prompt, onClose: () => { calls.push(['close']) }, onSkip: canSkip ? () => { calls.push(['skip']) } : undefined,
    }))
    const root = result.getByTestId('update-modal')
    const shown = {
      title: root.querySelector('h3')?.textContent,
      message: result.queryByTestId('update-modal-message')?.textContent ?? null,
      link: result.getByTestId('update-modal-release-link').textContent,
      error: texts(result.queryByTestId('update-modal-error')?.querySelectorAll('p') ?? []),
      buttons: texts(root.querySelectorAll('button')).filter(Boolean),
    }
    fireEvent.click(result.getByTestId('update-modal-release-link'))
    for (const id of ['update-modal-skip', 'update-modal-later', 'update-modal-close']) {
      const button = result.queryByTestId(id)
      if (button) fireEvent.click(button)
    }
    cleanup()
    return { prompt, canSkip, shown, calls }
  }

  // ---------- An install from the update window ----------

  async function recordInstall(prompt: Json, progress: Json | null, result: Json | null): Promise<unknown> {
    let report: (value: unknown) => void = () => {}
    let answer: (value: unknown) => void = () => {}
    Object.assign((window as unknown as { vialAPI: Json }).vialAPI, {
      updateInstall: () => new Promise((resolve) => { answer = resolve }),
      updateOnProgress: (callback: (value: unknown) => void) => { report = callback; return () => {} },
    })
    const Modal = UpdateAvailableModal as unknown as FunctionComponent<Json>
    const view = render(createElement(Modal, { prompt, onClose: () => {}, onSkip: () => {} }))
    const shown = (): Json => {
      const root = view.getByTestId('update-modal')
      const bar = view.queryByTestId('update-modal-progress')?.querySelector<HTMLElement>('.bg-accent')
      return {
        progress: view.queryByTestId('update-modal-progress')?.querySelector('p')?.textContent ?? null,
        bar: bar?.style.width ?? null,
        restarting: view.queryByTestId('update-modal-restarting')?.textContent ?? null,
        error: texts(view.queryByTestId('update-modal-error')?.querySelectorAll('p') ?? []),
        close: view.queryByTestId('update-modal-close') !== null,
        buttons: texts(root.querySelectorAll('button')).filter(Boolean),
      }
    }
    fireEvent.click(view.getByTestId('update-modal-install'))
    await flush()
    if (progress !== null) await act(async () => { report(progress) })
    const during = shown()
    if (result !== null) {
      await act(async () => { answer(result) })
      await flush()
    }
    const after = result === null ? null : shown()
    cleanup()
    return { progress, result, during, after }
  }

  const url = 'https://example.invalid/releases/v2.0.0'
  const available = { kind: 'available', version: '2.0.0', currentVersion: '1.2.3', releaseUrl: url }
  const tabs = [
    await recordTab(NOTICES),
    await recordTab(NOTICES.slice(0, 2)),
    await recordTab([]),
  ]
  const startup = [
    await recordStartup(null, NOTICES),
    await recordStartup('2026-03-05T12:00:00Z', NOTICES),
    await recordStartup('2026-05-01T00:00:00+09:00', NOTICES),
    await recordStartup('not a date', NOTICES.slice(0, 2)),
    await recordStartup(null, []),
  ]
  const about = [
    await recordAbout({ status: 'disabled' }),
    await recordAbout({ status: 'upToDate' }),
    await recordAbout({ status: 'available', version: '2.0.0', currentVersion: '1.2.3', releaseUrl: url, skipped: false }),
    await recordAbout({ status: 'available', version: '2.0.0', currentVersion: '1.2.3', releaseUrl: url, skipped: true }),
    await recordAbout({ status: 'failed', code: 'network' }),
  ]
  const update = [
    recordUpdate(available, true),
    recordUpdate(available, false),
    recordUpdate({ kind: 'failed', version: '2.0.0', code: 'signature', releaseUrl: url }, false),
    recordUpdate({ kind: 'failed', version: '2.0.0', code: 'previousAppNotRestored', releaseUrl: url, backupPath: '/tmp/old' }, false),
  ]
  const installs = [
    await recordInstall(available, null, { status: 'restarting' }),
    await recordInstall(available, { downloaded: 262144, total: null }, { status: 'failed', code: 'network', releaseUrl: url }),
    await recordInstall(available, { downloaded: 5, total: 8 }, { status: 'failed', code: 'signature', releaseUrl: url }),
    await recordInstall(available, { downloaded: 999, total: 1000 }, null),
    await recordInstall(available, { downloaded: 12, total: 10 }, null),
    await recordInstall(available, { downloaded: 1572864, total: 0 }, null),
  ]
  writeFileSync(join(FIXTURES, 'notices.json'), `${JSON.stringify({ tabs, startup, about, update, installs, legal: LEGAL_SECTIONS })}\n`)
}

await main()
