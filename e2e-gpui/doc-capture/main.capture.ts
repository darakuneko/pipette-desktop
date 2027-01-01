// SPDX-License-Identifier: GPL-2.0-or-later
//
// The main screenshot capture of the operation guide: the device-selection
// screen, Analyze on the seeded typing analytics, and the keymap editor of
// the virtual keyboard. The numbered names (`NN-name.png`) follow the
// guide's walk through the app.

import { test } from 'vitest'
import { captureAnalyze } from './phases-analyze'
import {
  captureBasicViews,
  captureInlineFavorites,
  captureKeyLabelApply,
  captureLayerPanel,
  captureMacroWindow,
  captureTileGrids,
  editKeyThroughPopover,
} from './phases-editor-details'
import {
  captureEditorWindows,
  captureJsonEditors,
  captureKeyboardTab,
  captureKeycodeTabs,
  captureLayers,
  captureStatusBar,
  captureToolbar,
} from './phases-editor'
import { captureDataWindow, captureDeviceSelection, captureSettingsWindow } from './phases-home'
import { seedMainCapture } from './seed'
import { captureDesktop, connectEditor, launch, relaunch } from './setup'

test('captures the device-selection screen, Analyze and the keymap editor', async (context) => {
  const desktop = await captureDesktop(context)
  // The first start writes this machine's hash, which the analytics seed
  // reads.
  const first = await launch(desktop)
  const app = await relaunch(first, () => seedMainCapture(desktop.userData))

  await captureDeviceSelection(app)
  await captureDataWindow(app)
  await captureSettingsWindow(app)
  await captureAnalyze(app)

  await connectEditor(app)
  await captureLayers(app)
  await captureKeycodeTabs(app)
  await captureKeyboardTab(app)
  await captureToolbar(app)
  await captureEditorWindows(app)
  await captureJsonEditors(app)
  await captureStatusBar(app)
  await captureKeyLabelApply(app)
  await captureInlineFavorites(app)
  await editKeyThroughPopover(app)
  await captureBasicViews(app)
  await captureLayerPanel(app)
  await captureTileGrids(app)
  await captureMacroWindow(app)
})
