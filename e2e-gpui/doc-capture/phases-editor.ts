// SPDX-License-Identifier: GPL-2.0-or-later
//
// The captures of the keymap editor's main parts: the overview, the layers,
// the keycode tabs, the Keyboard tab, the toolbar and Typing Test, the
// editor windows, the JSON editors and the status bar. overlay-tools.capture.ts
// takes the panel behind the menu button.

import type { App } from '../helpers/app'
import { shootElement, shootWindow } from './camera'
import { clickThroughUnlock } from './setup'
import { hovered, pause } from './ui'

export async function captureLayers(app: App): Promise<void> {
  await shootWindow(app, '02-keymap-editor-overview')
  await shootWindow(app, '03-layer-0')
  for (const [layer, name] of [[1, '04-layer-1'], [2, '05-layer-2']] as const) {
    await app.click(`layer-num-${layer}`)
    await shootWindow(app, name)
  }
  await app.click('layer-num-0')
}

/** The picker's tabs; Basic has its own views (phases-editor-details.ts). */
const KEYCODE_TABS = [
  'layers',
  'modifiers',
  'system',
  'midi',
  'lighting',
  'tapDance',
  'macro',
  'combo',
  'keyOverride',
  'altRepeatKey',
  'behavior',
  'user',
]

export async function captureKeycodeTabs(app: App): Promise<void> {
  await app.shown('picker-tab-basic')
  for (const tab of KEYCODE_TABS) {
    // The virtual keyboard has no MIDI tab.
    if (!(await app.exists(`picker-tab-${tab}`))) continue
    await app.click(`picker-tab-${tab}`)
    await shootWindow(app, `tab-${tab}`)
  }
  await app.click('picker-tab-basic')
}

export async function captureKeyboardTab(app: App): Promise<void> {
  await app.click('picker-tab-keyboard')
  await app.shown('picker-device-pipette:virtual-device')
  await shootWindow(app, 'keyboard-tab-device-list')
  await app.click('picker-device-pipette:virtual-device')
  await app.gone('picker-device-pipette:virtual-device')
  await shootWindow(app, 'keyboard-tab-keymap')
  await app.click('picker-tab-basic')
}

export async function captureToolbar(app: App): Promise<void> {
  await shootWindow(app, 'toolbar')

  await app.click('zoom-in-button')
  await app.click('zoom-in-button')
  await hovered(app, 'zoom-in-button')
  await shootWindow(app, 'zoom-in', { keepPointer: true })
  await app.click('zoom-out-button')
  await app.click('zoom-out-button')

  await clickThroughUnlock(app, 'typing-test-button')
  await app.shown('typing-words')
  // The countdown before the words.
  await pause(3500)
  await shootWindow(app, 'typing-test')
  await app.click('typing-test-button')
  await app.shown('picker-tab-basic')
}

export async function captureEditorWindows(app: App): Promise<void> {
  await app.click('picker-tab-lighting')
  await app.click('lighting-settings-btn')
  await app.shown('lighting-modal')
  await shootWindow(app, 'lighting-modal')
  await app.click('lighting-modal-close')
  await app.gone('lighting-modal')

  // Each entry's tab, and the window its first tile opens.
  const editors = [
    { tab: 'combo', name: 'combo', tile: 'combo-tile-0', window: 'combo-modal' },
    { tab: 'keyOverride', name: 'key-override', tile: 'ko-tile-0', window: 'ko-modal' },
    { tab: 'altRepeatKey', name: 'alt-repeat-key', tile: 'arep-tile-0', window: 'ar-modal' },
  ]
  for (const editor of editors) {
    await app.click(`picker-tab-${editor.tab}`)
    await shootWindow(app, `${editor.name}-modal`)
    await app.click(editor.tile)
    await app.shown(editor.window)
    await shootWindow(app, `${editor.name}-detail`)
    await app.click(`${editor.window}-close`)
    await app.gone(editor.window)
  }
}

export async function captureJsonEditors(app: App): Promise<void> {
  const editors = [
    { tab: 'tapDance', button: 'tap-dance-json-editor-btn', name: 'json-editor-tap-dance' },
    { tab: 'macro', button: 'macro-json-editor-btn', name: 'json-editor-macro' },
  ]
  for (const editor of editors) {
    await app.click(`picker-tab-${editor.tab}`)
    await app.click(editor.button)
    await app.shown('json-editor')
    await shootWindow(app, editor.name)
    await app.key('escape')
    await app.gone('json-editor')
  }
}

export async function captureStatusBar(app: App): Promise<void> {
  await shootElement(app, 'status-bar', 'status-bar')
}
