// SPDX-License-Identifier: GPL-2.0-or-later
//
// The View Matrix screenshots. Scene A connects the virtual keyboard and
// captures the View Wires overlay on the editor, the View Matrix modal, a
// selected key, and the duplicate-position highlight. Scene B, after a fresh launch,
// loads a direct-pin dummy definition (e2e_direct_pin.json, a
// degenerate 1x6 matrix) to show both Row/Col selects offering the widened
// 0..5 range.
//
//   pnpm doc:screenshots --spec e2e-tauri/doc-capture/specs/view-matrix.ts

import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { clickIntoFileDialog, VIRTUAL_DEVICE_NAME } from '../../helpers/app'
import {
  captureNamed,
  connectToDevice,
  dismissNotificationModal,
  openOverlayTab,
  outputDirectory,
  overlayTabNotFoundMessage,
  prepareCapture,
  relaunchApp,
  resetToEditorMode,
  waitForUnlockDialog,
} from '../common'
import { Page } from '../page'

const DIRECT_PIN_FIXTURE = resolve(dirname(fileURLToPath(import.meta.url)), '../../../src-tauri/crates/pipette-ui/tests/fixtures/definitions/e2e_direct_pin.json')

const MODAL = '[data-testid="view-matrix-modal"]'

/** Open the View Matrix modal through the View Matrix card's Edit button
 *  (the Keycodes Overlay Panel's Tools tab), then wait for the modal to
 *  mount. openOverlayTab (`common.ts`) already handles the case where Tools
 *  is the panel's only tab (tab bar absent, content already active).
 *  Opening the modal closes the overlay panel, so there is nothing to close
 *  afterwards. */
async function openViewMatrix(page: Page): Promise<void> {
  if (!(await openOverlayTab(page, 'tools'))) {
    throw new Error(overlayTabNotFoundMessage('tools'))
  }
  await page.locator('[data-testid="overlay-view-matrix-edit"]').click()
  await page.locator(MODAL).waitFor({ state: 'visible', timeout: 10_000 })
  await page.waitForTimeout(500)
}

/** Pick `value` on the modal's Row or Col select: its trigger, then the
 *  option of the list that opens above it (option `n` is the n+1th). */
async function pickAxis(page: Page, axis: 'row' | 'col', value: number): Promise<void> {
  await page.locator(`[data-testid="view-matrix-${axis}-select"]`).click()
  const option = page.locator(`[data-testid="view-matrix-${axis}-select-listbox"] [role="option"]:nth-child(${value + 1})`)
  await option.waitFor({ state: 'visible', timeout: 5_000 })
  await option.click()
}

/** Close the modal with its ×. */
async function closeViewMatrix(page: Page): Promise<void> {
  await page.locator('[data-testid="view-matrix-close"]').click()
  await page.locator(MODAL).waitFor({ state: 'hidden', timeout: 10_000 })
  await page.waitForTimeout(300)
}

/** Set the View Wires button to `on` in the modal's footer, idempotently
 *  (reads `aria-pressed` first so a call that finds it already in the
 *  target state is a no-op click-wise), then close the modal, so the next
 *  shot is of normal editing. */
async function setViewMatrixWires(page: Page, on: boolean): Promise<void> {
  await openViewMatrix(page)
  const toggle = page.locator('[data-testid="view-matrix-wires-toggle"]')
  const pressed = (await toggle.getAttribute('aria-pressed')) === 'true'
  if (pressed !== on) {
    await toggle.click()
    await page.waitForTimeout(300)
  }
  await closeViewMatrix(page)
}

/** Click the modal's key at physical matrix position "row,col" — this
 *  selects it for the footer's Row/Col selects. Scoped to the modal: the
 *  editor underneath draws the same data-key-pos keys. */
async function clickKey(page: Page, row: number, col: number): Promise<void> {
  await page.locator(`${MODAL} g[data-key-pos="${row},${col}"]`).first().click()
  await page.waitForTimeout(400)
}

// --- Scene A: virtual device --------------------------------------------

async function captureVirtualDeviceScene(page: Page): Promise<void> {
  console.log('\n=== Scene A: View Matrix on the virtual device ===')

  console.log(`Looking for ${VIRTUAL_DEVICE_NAME}...`)
  const connected = await connectToDevice(page, VIRTUAL_DEVICE_NAME)
  if (!connected) throw new Error(`Device "${VIRTUAL_DEVICE_NAME}" not found`)

  await dismissNotificationModal(page)
  await waitForUnlockDialog(page)
  await resetToEditorMode(page)

  // View Wires overlay — captured during normal editing (it shows in the
  // modal too, but this shot is meant to show it over an ordinary keymap,
  // not the modal's R/C legends). The button is in the modal's footer, so
  // the helper closes the modal before the shot, then turns View Wires back
  // off below — the view-matrix-mode/selected/duplicate shots are taken
  // without the overlay.
  await setViewMatrixWires(page, true)
  await captureNamed(page, 'view-matrix-wires')
  await setViewMatrixWires(page, false)

  await openViewMatrix(page)
  // The modal: R/C key legends, the zoom row under the keymap, footer
  // with blank Row/Col selects.
  await captureNamed(page, 'view-matrix-mode')

  // Select one key — the Row/Col selects populate with its effective
  // position (physical 1,1 — no override yet).
  await clickKey(page, 1, 1)
  await captureNamed(page, 'view-matrix-selected')

  // Collide: move the selected key's Row to 0 so its effective position
  // (0,1) matches physical key (0,1) — both get the duplicate fill. Then
  // deselect (background click) so the selection highlight doesn't cover
  // one of the two warning-colored keys in the shot.
  await pickAxis(page, 'row', 0)
  await page.waitForTimeout(500)
  await page.locator(`${MODAL} [data-testid="primary-pane"]`).click({ position: { x: 10, y: 10 } })
  await page.waitForTimeout(400)
  await captureNamed(page, 'view-matrix-duplicate')

  // Reset (2-step confirm) clears the override just written.
  await page.locator('[data-testid="view-matrix-reset-button"]').click()
  await page.locator('[data-testid="view-matrix-reset-confirm-button"]').click()
  await page.waitForTimeout(500)

  // Close the modal so the app quits from the normal editor state.
  await closeViewMatrix(page)
}

// --- Scene B: direct-pin dummy definition --------------------------------

async function captureDirectPinScene(page: Page): Promise<void> {
  console.log('\n=== Scene B: View Matrix on a direct-pin keyboard (dummy) ===')

  // The dummy button opens a file dialog; the development tools answer it
  // with the fixture.
  const dummyBtn = page.locator('[data-testid="dummy-button"]')
  await dummyBtn.waitFor({ state: 'visible', timeout: 10_000 })
  await clickIntoFileDialog('[data-testid="dummy-button"]', DIRECT_PIN_FIXTURE)

  await page.locator('[data-testid="editor-content"]').waitFor({ state: 'visible', timeout: 20_000 })
  await page.waitForTimeout(2000)
  await dismissNotificationModal(page)

  await openViewMatrix(page)

  // Select the last key (physical 0,5 on the 1x6 matrix) and move its Row
  // to 5: both selects span 0..5 (max of rows/cols), so the shot shows
  // Row 5 / Col 5 despite the single-row physical matrix. The dummy flow
  // never calls applyDevicePrefs (no uid), so nothing persists to disk.
  await clickKey(page, 0, 5)
  await pickAxis(page, 'row', 5)
  await page.waitForTimeout(500)
  await captureNamed(page, 'view-matrix-direct-pin')
}

describe('View Matrix screenshots', () => {
  it('captures View Matrix on the virtual keyboard and on a direct-pin definition', async () => {
    const page = new Page()
    await prepareCapture(page)
    await captureVirtualDeviceScene(page)

    // Scene B starts from a fresh launch on the device-selection screen.
    await relaunchApp()
    await prepareCapture(page)
    await captureDirectPinScene(page)

    console.log(`\nScreenshots saved to: ${outputDirectory()}`)
  })
})
