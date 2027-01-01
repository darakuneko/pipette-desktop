// SPDX-License-Identifier: GPL-2.0-or-later
//
// How every capture starts: a desktop of its own (../helpers/desktop.ts) in
// the en_US locale, the app on it with the virtual keyboard only, and the
// device list on screen in the light theme.

import { execFileSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { join } from 'node:path'
import type { TestContext } from 'vitest'
import { App } from '../helpers/app'
import type { Desktop } from '../helpers/desktop'
import { readJson, writeJson } from '../helpers/files'
import { desktopFor } from '../helpers/session'
import { until } from '../helpers/until'
import { picture } from './camera'
import { assertCaptureUserData } from './paths'

/** The virtual keyboard's uid as the app stores it on disk. */
export const VIRTUAL_UID = '0x004b504754524956'

/** Larger than the window, so that all of it is on the screen wherever the
 *  app puts it. */
const SCREEN = '1600x1200x24'

const X_INPUT = join(import.meta.dirname, '..', 'tools', 'x-input.py')

/** Runs tools/x-input.py on the desktop's X server. */
export function xInput(desktop: Desktop, ...args: string[]): void {
  execFileSync('python3', [X_INPUT, ...args], { env: desktop.env })
}

export async function captureDesktop(context: TestContext): Promise<Desktop> {
  const desktop = await desktopFor(context, SCREEN)
  assertCaptureUserData(desktop.userData, desktop.env)
  // Numbers and dates are written as on an English (US) desktop.
  desktop.env.LANG = 'en_US.UTF-8'
  desktop.env.LC_ALL = 'en_US.UTF-8'
  desktop.env.TZ = 'UTC'
  // The X server's pointer starts in the middle of the screen, over the app's
  // window, which would draw what is under it as hovered. In the corner it is
  // outside every window of the app, also the compact view-only one.
  xInput(desktop, 'warp', '0', '0')
  return desktop
}

/** Sets keys of the app's config.json, which the next start reads. */
export function editConfig(desktop: Desktop, changes: Record<string, unknown>): void {
  const path = join(desktop.userData, 'config.json')
  const config = existsSync(path) ? readJson(path) : {}
  writeJson(path, { ...config, ...changes })
}

/** The mean brightness of the window, 0 to 255. */
async function brightness(app: App): Promise<number> {
  const { data } = await picture(app)
  let sum = 0
  for (let i = 0; i < data.length; i += 4) sum += 0.299 * data[i] + 0.587 * data[i + 1] + 0.114 * data[i + 2]
  return sum / (data.length / 4)
}

/** Closes the startup notice if one is up; the capture's apps have no notice
 *  server unless a test says so. */
export async function dismissNotice(app: App): Promise<void> {
  if (await app.exists('notification-modal')) {
    await app.click('notification-modal-close')
    await app.gone('notification-modal')
  }
}

/** Starts the app and waits for the device list, in the light theme. */
export async function launch(desktop: Desktop, env: Record<string, string> = {}): Promise<App> {
  const app = await App.launch(desktop, env)
  await app.shown('device-button-0')
  await dismissNotice(app)
  await until('a light theme', async () => (await brightness(app)) > 160, 10_000)
  return app
}

/** Quits the app and starts it again on the device list, running
 *  `whileStopped` (the seed of the files the next start reads) in between.
 *  The last connected keyboard is forgotten first: with it the app would
 *  connect on its own. */
export async function relaunch(
  app: App,
  whileStopped?: () => void | Promise<void>,
  env: Record<string, string> = {},
): Promise<App> {
  await app.quit()
  editConfig(app.desktop, { lastDevice: null })
  await whileStopped?.()
  return launch(app.desktop, env)
}

/** Holds the unlock keys if the unlock dialog is up. */
export async function unlockIfAsked(app: App): Promise<void> {
  if (await app.exists('unlock-dialog')) await app.unlock()
}

/** Clicks a control the locked keyboard asks the unlock for, and unlocks. */
export async function clickThroughUnlock(app: App, id: string): Promise<void> {
  await app.click(id)
  await new Promise((done) => setTimeout(done, 300))
  await unlockIfAsked(app)
}

/** Connects the virtual keyboard from the device list, to its keymap. */
export async function connectEditor(app: App): Promise<void> {
  await app.connect()
  await unlockIfAsked(app)
}
