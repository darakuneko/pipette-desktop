// SPDX-License-Identifier: GPL-2.0-or-later
//
// Makes fixtures/tauri-data: a data folder written by the Tauri app of
// version 0.6.4, for tests/tauri-data.e2e.ts. In a checkout of the tag
// v0.6.4, build its e2e app (`pnpm build:debug`), put this file at the same
// path there and run, from the root of that checkout:
//
//   xvfb-run --auto-servernum --server-args="-screen 0 1920x1200x24" \
//     dbus-run-session -- npx wdio run e2e-tauri/wdio.conf.ts \
//     --spec "$PWD/e2e-gpui/tools/make-tauri-data-folder.e2e.ts"
//
// Then bring its e2e-gpui/fixtures/tauri-data back. The typing day is of the
// day before and of the machine that ran it; the test that reads the folder
// gives it to its own machine.

import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  connectVirtualKeyboard,
  invokeCommand,
  openOverlayTab,
  setToolsToggle,
  vialApi,
  VIRTUAL_DEVICE_NAME,
} from '../../e2e-tauri/helpers/app'
import { userDataPath } from '../../e2e-tauri/helpers/driver'

const OUT = join(import.meta.dirname, '..', 'fixtures', 'tauri-data')
const SAMPLES = join(import.meta.dirname, '..', '..', 'sample-packs')
const sample = (path: string): unknown => JSON.parse(readFileSync(join(SAMPLES, path), 'utf8'))

type Saved = { success: boolean; data?: { id: string } }

describe('the Tauri data folder', () => {
  it('is written', async () => {
    await connectVirtualKeyboard()
    let uid = ''
    await browser.waitUntil(async () => {
      const stored = await vialApi<{ uid: string; name: string }[]>('listStoredKeyboards')
      uid = stored.find((kb) => kb.name === VIRTUAL_DEVICE_NAME)?.uid ?? ''
      return uid !== ''
    })
    await setToolsToggle('overlay-auto-advance-toggle', false)
    await openOverlayTab('data')
    await $('[data-testid="layout-store-save-input"]').setValue('Tauri layout')
    await $('[data-testid="layout-store-save-submit"]').click()
    await browser.waitUntil(async () => {
      const listed = await vialApi<{ entries?: unknown[] }>('snapshotStoreList', uid)
      return listed.entries?.length === 1
    })
    const tapDance = { type: 'tapDance', data: { onTap: 4, onHold: 0, onDoubleTap: 0, onTapHold: 0, tappingTerm: 200 } }
    await vialApi('favoriteStoreSave', 'tapDance', JSON.stringify(tapDance), 'Tauri favorite')
    const language = await vialApi<Saved>('i18nPackImportApply', sample('i18n/i18n-packs-Japanese.json'))
    const theme = await vialApi<Saved>('themePackImportApply', sample('themes/catppuccin-mocha.json'))
    await vialApi('appConfigSet', 'language', `pack:${language.data?.id}`)
    await vialApi('appConfigSet', 'theme', `pack:${theme.data?.id}`)
    const hash = await invokeCommand<string>('dev_typing_analytics_machine_hash')
    await browser.pause(2_000)

    rmSync(OUT, { recursive: true, force: true })
    mkdirSync(OUT, { recursive: true })
    for (const part of ['config.json', 'sync']) {
      cpSync(userDataPath(part), join(OUT, part), { recursive: true, force: true, errorOnExist: false })
    }
    const scope = 'linux|e2e|x64|keyboard'
    const day = new Date(Date.now() - 86_400_000).toISOString().slice(0, 10)
    const noon = Date.parse(`${day}T12:00:00.000Z`)
    const row = (kind: string, id: string, payload: Record<string, unknown>): string =>
      `${JSON.stringify({ id, kind, updated_at: noon, payload })}\n`
    const config = JSON.parse(readFileSync(join(OUT, 'config.json'), 'utf8')) as Record<string, unknown>
    // Kept off the fixture: the window of the machine that made it, and the
    // log files the e2e harness turns on.
    delete config.windowState
    delete config.debugMode
    writeFileSync(join(OUT, 'config.json'), JSON.stringify(config, null, 2))
    const device = join(OUT, 'sync', 'keyboards', uid, 'devices', hash)
    mkdirSync(device, { recursive: true })
    writeFileSync(
      join(device, `${day}.jsonl`),
      row('scope', `scope|${scope}`, {
        id: scope,
        machineHash: hash,
        osPlatform: 'linux',
        osRelease: 'e2e',
        osArch: 'x64',
        keyboardUid: uid,
        keyboardVendorId: 0x7a79,
        keyboardProductId: 0xf063,
        keyboardProductName: VIRTUAL_DEVICE_NAME,
      }) +
        row('minute-stats', `minute-stats|${scope}|${noon}`, {
          scopeId: scope,
          minuteTs: noon,
          keystrokes: 120,
          activeMs: 40_000,
          intervalAvgMs: 180,
          intervalMinMs: 60,
          intervalP25Ms: 120,
          intervalP50Ms: 170,
          intervalP75Ms: 220,
          intervalMaxMs: 600,
        }),
    )
  })
})
