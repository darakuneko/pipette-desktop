// SPDX-License-Identifier: GPL-2.0-or-later
//
// The captures of the keymap editor's details: the Key Label simulation and
// its apply window, the inline favorites, the key popover's settings, the
// Basic tab's views, the layer panel, the tile grids and the macro window.
// key-popover.capture.ts takes the popover's pictures.

import type { App } from '../helpers/app'
import { shootElement, shootWindow } from './camera'
import { COLEMAK_NAME } from './seed'
import { centre, choose, deselect, hovered, openKeyPopover } from './ui'

export async function captureKeyLabelApply(app: App): Promise<void> {
  await choose(app, 'layout-select', COLEMAK_NAME)
  await app.shown('keymap-pack-tab-simulation')
  await shootWindow(app, 'key-label-simulation-tabs')
  await app.click('keymap-pack-apply-button')
  await app.shown('keymap-apply-confirm-modal')
  await shootWindow(app, 'key-label-keymap-apply-modal')
  await app.click('keymap-apply-confirm-cancel')
  await app.gone('keymap-apply-confirm-modal')
  await choose(app, 'layout-select', 'QWERTY (Default)')
}

export async function captureInlineFavorites(app: App): Promise<void> {
  await app.click('picker-tab-tapDance')
  await app.click('td-tile-0')
  await app.shown('td-modal')
  await shootWindow(app, 'inline-favorites')
  await app.click('td-modal-close')
  await app.gone('td-modal')
}

/** Turns the top left key into a Layer-Tap through the popover, which the
 *  pictures after it show, with the change to undo. */
export async function editKeyThroughPopover(app: App): Promise<void> {
  await app.click('picker-tab-basic')
  await openKeyPopover(app)
  await app.click('popover-mode-mod-mask')
  await app.click('mod-LSft')
  await app.click('popover-mode-mod-mask')
  await app.click('popover-mode-lt')
  await app.click('popover-close')
  await app.gone('popover-search-input')
}

export async function captureBasicViews(app: App): Promise<void> {
  for (const [label, view] of [['ANSI', 'ansi'], ['ISO', 'iso'], ['JIS', 'jis'], ['LIST', 'list']]) {
    await choose(app, 'picker-view', label)
    await shootWindow(app, `basic-${view}-view`)
  }
  await choose(app, 'picker-view', 'ANSI')
}

export async function captureLayerPanel(app: App): Promise<void> {
  await app.click('layer-panel-collapse')
  await hovered(app, 'layer-panel-expand')
  await shootWindow(app, 'layer-panel-collapsed', { keepPointer: true })
  await app.click('layer-panel-expand')
  await hovered(app, 'layer-panel-collapse')
  await shootWindow(app, 'layer-panel-expanded', { keepPointer: true })
}

export async function captureTileGrids(app: App): Promise<void> {
  const grids = [
    { tab: 'tapDance', tile: 'td-tile-0', name: 'td-tile-grid' },
    { tab: 'macro', tile: 'macro-tile-0', name: 'macro-tile-grid' },
    { tab: 'combo', tile: 'combo-tile-0', name: 'combo-tile-grid' },
    { tab: 'keyOverride', tile: 'ko-tile-0', name: 'ko-tile-grid' },
    { tab: 'altRepeatKey', tile: 'arep-tile-0', name: 'ar-tile-grid' },
  ]
  // The key selected by the popover would stay marked.
  for (const grid of grids) {
    await app.click(`picker-tab-${grid.tab}`)
    await app.shown(grid.tile)
    await shootWindow(app, grid.name)
  }
  await app.click('picker-tab-basic')
}

export async function captureMacroWindow(app: App): Promise<void> {
  await app.click('picker-tab-macro')
  await deselect(app)
  // Macro 1 holds a key, so it has an edit mode; macro 0 holds text.
  await app.click('macro-tile-1')
  await shootElement(app, 'macro-list-mode', 'macro-modal')

  await app.click('macro-key-0-0-key')
  const close = await app.shown('macro-close-edit')
  // The pointer on the key shows its delete button; the picture is taken
  // before the key's tooltip.
  await app.pointer('move', ...centre(await app.shown('macro-key-0-0-key')))
  await shootElement(app, 'macro-edit-mode', 'macro-modal', { keepPointer: true, at: 'once' })
  await app.clickAt(...centre(close))
  await app.click('macro-modal-close')
  await app.gone('macro-modal')
}
