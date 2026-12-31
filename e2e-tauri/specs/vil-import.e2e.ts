// SPDX-License-Identifier: GPL-2.0-or-later
//
// Importing a vial-gui `.vil` file that has less than the keyboard: the
// keyboard keeps what the file does not have, no old macro stays behind the
// file's, a file whose macros do not fit is refused before any write, and
// macro text that cannot be typed is left out only after asking.
// The tests share one app session and run in order.

import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { $, browser, expect } from '@wdio/globals'
import {
  EDITOR_SELECTOR,
  VIRTUAL_DEVICE_NAME,
  clickIntoFileDialog,
  connectVirtualKeyboard,
  openOverlayTab,
  openToolsOverlay,
  recordPageErrors,
  recordedPageErrors,
  restartApp,
  tid,
  unlockIfAsked,
  vialApi,
  virtualDevice,
} from '../helpers/app'
import { userDataPath } from '../helpers/driver'

const MACRO_BUFFER_SIZE = 900
const LAYER_NAMES = ['Base', 'Nav', 'Sym', 'Fn']
const QSID_TAPPING_TERM = 7
const KC_Q = 0x14

const FILE_STATUS = tid('layout-store-file-status')

/** What of the virtual keyboard the file must not change. */
interface Kept {
  lastLayer: number[]
  combo: unknown
}

async function readKept(): Promise<Kept> {
  // Layer 3 of 4 layers of 5 x 14 keys, two bytes each.
  return { lastLayer: await vialApi<number[]>('getKeymapBuffer', 3 * 5 * 14 * 2, 28), combo: await vialApi('getCombo', 0) }
}

describe('Tauri build .vil import', () => {
  const dir = mkdtempSync(join(tmpdir(), 'pipette-e2e-vil-'))
  let uid = ''

  /** Imports a vial-gui file of one key with `rest` through the file dialog. */
  async function importFile(name: string, rest: Record<string, unknown>): Promise<void> {
    const path = join(dir, name)
    const file = { version: 1, uid: '@uid', vial_protocol: 6, via_protocol: 9, layout: [[['KC_Q']]], encoder_layout: [], layout_options: 0, ...rest }
    // The uid is a JSON number beyond what JSON.stringify can write exactly.
    writeFileSync(path, JSON.stringify(file).replace('"@uid"', BigInt(uid).toString()))
    await openToolsOverlay()
    await clickIntoFileDialog(tid('overlay-import-vil'), path)
  }

  before(async () => {
    await connectVirtualKeyboard()
    await browser.waitUntil(
      async () => {
        const stored = await vialApi<{ uid: string; name: string }[]>('listStoredKeyboards')
        uid = stored.find((kb) => kb.name === VIRTUAL_DEVICE_NAME)?.uid ?? ''
        return uid !== ''
      },
      { timeoutMsg: 'the connected keyboard was not stored under its name' },
    )
    await vialApi('pipetteSettingsPatch', uid, { layerNames: LAYER_NAMES })
    await restartApp()
    // The app reopens the keyboard of the last session, with the names.
    await $(EDITOR_SELECTOR).waitForDisplayed({ timeout: 20_000 })
    await recordPageErrors()
    await virtualDevice.setUnlockCounterMax(3)
  })

  after(() => rmSync(dir, { recursive: true, force: true }))

  it('refuses macros that do not fit, before the unlock and the first write', async () => {
    const macros = await vialApi<number[]>('getMacroBuffer', MACRO_BUFFER_SIZE)
    const [, firstKey] = await vialApi<number[]>('getKeymapBuffer', 0, 2)
    await importFile('large.vil', { macro: [[['text', 'A'.repeat(MACRO_BUFFER_SIZE)]]] })
    await browser.waitUntil(async () => (await browser.execute(() => document.body.textContent ?? '')).includes('do not fit'), {
      timeoutMsg: 'the refusal was not shown',
    })
    expect((await virtualDevice.getState()).unlocked).toBe(false)
    expect(await vialApi('getMacroBuffer', MACRO_BUFFER_SIZE)).toEqual(macros)
    expect((await vialApi<number[]>('getKeymapBuffer', 0, 2))[1]).toBe(firstKey)
  })

  it('takes a smaller file and keeps the rest of the keyboard', async () => {
    const kept = await readKept()
    await importFile('small.vil', { macro: [[['text', 'Q']]], settings: { [QSID_TAPPING_TERM]: 150 } })
    await unlockIfAsked()
    await browser.waitUntil(
      async () => {
        const status = $(FILE_STATUS)
        return (await status.isExisting()) && ((await status.getAttribute('class')) ?? '').includes('text-accent')
      },
      { timeoutMsg: 'the file was not imported' },
    )

    // On the keyboard.
    expect(await vialApi('getKeymapBuffer', 0, 2)).toEqual([0, KC_Q])
    expect(await vialApi('getMacroBuffer', MACRO_BUFFER_SIZE)).toEqual([0x51, ...new Array<number>(MACRO_BUFFER_SIZE - 1).fill(0)])
    expect((await vialApi<number[]>('qmkSettingsGet', QSID_TAPPING_TERM)).slice(0, 2)).toEqual([150, 0])
    expect(await readKept()).toEqual(kept)
    const settings = JSON.parse(readFileSync(userDataPath('sync', 'keyboards', uid, 'pipette_settings.json'), 'utf8')) as { layerNames: string[] }
    expect(settings.layerNames).toEqual(LAYER_NAMES)

    // On screen, and so in the next save.
    const saved = join(dir, 'saved.vil')
    await openOverlayTab('data')
    await clickIntoFileDialog(tid('layout-store-current-export-vil'), saved)
    await browser.waitUntil(() => { try { return readFileSync(saved, 'utf8').length > 0 } catch { return false } }, {
      timeoutMsg: 'the layout was not saved',
    })
    const vil = JSON.parse(readFileSync(saved, 'utf8')) as { layout: unknown[][][]; combo: unknown[]; macro: unknown[]; settings: Record<string, number> }
    expect(vil.layout).toHaveLength(4)
    expect(vil.layout[0][0][0]).toBe('KC_Q')
    expect(vil.layout[3].flat()).not.toContain(-1)
    expect(vil.combo).toHaveLength(32)
    expect(vil.macro).toEqual([[['text', 'Q']], ...new Array<unknown[]>(15).fill([])])
    expect(vil.settings[QSID_TAPPING_TERM]).toBe(150)
    expect(Object.keys(vil.settings).length).toBeGreaterThan(20)
  })

  it('asks before it leaves out macro text that a macro cannot type, and reads hex keycodes', async () => {
    const macros = await vialApi<number[]>('getMacroBuffer', MACRO_BUFFER_SIZE)
    const file = { layout: [[['0xb04']]], macro: [[['tap', 'KC_A'], ['text', 'é!']]] }
    // WebDriver closes a native dialog that is open during any other command,
    // so the page's `confirm` answers for itself and keeps what it was asked.
    const answerWith = (accept: boolean): Promise<void> => browser.execute((answer: boolean) => {
      const page = window as unknown as { __e2eAsked: string[] }
      page.__e2eAsked = []
      window.confirm = (message) => { page.__e2eAsked.push(message ?? ''); return answer }
    }, accept)
    const waitUntilAsked = (): Promise<true | void> => browser.waitUntil(
      () => browser.execute(() => (window as unknown as { __e2eAsked: string[] }).__e2eAsked.some((message) => message.includes('M0'))),
      { timeoutMsg: 'the macro was not named before the import' },
    )

    await answerWith(false)
    await importFile('text.vil', file)
    await waitUntilAsked()
    expect(await vialApi('getMacroBuffer', MACRO_BUFFER_SIZE)).toEqual(macros)

    await answerWith(true)
    await importFile('text.vil', file)
    await waitUntilAsked()
    await browser.waitUntil(async () => (await vialApi<number[]>('getMacroBuffer', 5)).join() === '1,1,4,33,0', {
      timeoutMsg: 'the rest of the macro was not imported',
    })
    expect(await vialApi('getKeymapBuffer', 0, 2)).toEqual([0x0b, 0x04])
  })

  it('logged no page errors', async () => {
    expect(await recordedPageErrors()).toEqual([])
  })
})
