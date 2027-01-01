// SPDX-License-Identifier: GPL-2.0-or-later
//
// The captures of the device-selection screen: the screen itself and its
// File tab, the Data window's tree, and the Settings window.

import type { App } from '../helpers/app'
import { shootWindow } from './camera'

export async function captureDeviceSelection(app: App): Promise<void> {
  await shootWindow(app, '01-device-selection')
  await app.click('tab-file')
  await app.gone('device-button-0')
  await shootWindow(app, 'file-tab')
  await app.click('tab-keyboard')
}

export async function captureDataWindow(app: App): Promise<void> {
  await app.click('data-button')
  await app.click('nav-local')
  await app.click('nav-local-favorites')
  await app.click('nav-fav-tapDance')
  await app.shown('data-modal-fav-entry-label-doc-td-1')
  await shootWindow(app, 'data-sidebar-favorites')

  await app.click('nav-local-keyboards')
  await app.click('nav-kb-doc-dummy-uid-1')
  await app.when('data-nav-breadcrumb', 'to name the keyboard', (e) => e.label?.endsWith('Corne') === true)
  await shootWindow(app, 'data-sidebar-keyboard-saves')

  await app.click('nav-local-application')
  await app.shown('data-import-export-desc')
  await shootWindow(app, 'data-sidebar-application')

  await app.click('nav-sync')
  await app.shown('nav-sync-cloud-data')
  await shootWindow(app, 'data-sidebar-sync')

  await app.click('data-modal-close')
  await app.gone('data-modal')
}

export async function captureSettingsWindow(app: App): Promise<void> {
  await app.settings('tools')
  await app.shown('settings-default-layout-selector')
  // The default size shows the defaults and the zoom row without scrolling,
  // so both pictures are of the same state.
  await shootWindow(app, 'settings-defaults')
  await app.shown('settings-zoom-factor-input')
  await shootWindow(app, 'settings-zoom')
  await app.click('settings-close')
  await app.gone('settings-modal')
}
