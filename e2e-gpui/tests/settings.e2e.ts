// SPDX-License-Identifier: GPL-2.0-or-later
//
// Debug Mode's log files, and what a restart keeps of the look: the theme,
// the zoom and the window's size.

import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'
import { App } from '../helpers/app'
import type { Desktop } from '../helpers/desktop'
import { readJson, writeJson } from '../helpers/files'
import { desktopFor } from '../helpers/session'
import { until } from '../helpers/until'

const VERSION_LINE = /\[INFO\] Pipette \d+\.\d+\.\d+\S* on linux \S+ \((x64|arm64)\)/

/** The size of the app's window on the screen. */
function windowSize(desktop: Desktop): string {
  const tree = execFileSync('xwininfo', ['-root', '-tree'], { env: desktop.env }).toString()
  return /"app\.pipette\.desktop"\)\s+(\d+x\d+)/.exec(tree)?.[1] ?? ''
}

test('writes the log files while Debug Mode is on and removes them after', async (context) => {
  const desktop = await desktopFor(context)
  const log = join(desktop.userData, 'logs', 'pipette-0.log')
  let app = await App.launch(desktop)
  await app.settings('tools')
  await app.toggle('settings-debug-mode-row')
  // Switched on: the version and the system come first, without a restart.
  await until('the version line', () => existsSync(log) && VERSION_LINE.test(readFileSync(log, 'utf8')))
  // The lines of the quit go to the file.
  expect(await app.quit()).toBe(0)
  expect(readFileSync(log, 'utf8')).toContain('[quit] sequence ended')

  app = await App.launch(desktop)
  const versionLines = (): number => readFileSync(log, 'utf8').split('\n').filter((line) => VERSION_LINE.test(line)).length
  await until('the version line of this start', () => versionLines() === 2)
  await app.settings('tools')
  await app.toggle('settings-debug-mode-row')
  await until('the log file to go', () => !existsSync(log))
  expect(await app.quit()).toBe(0)
  expect(existsSync(log)).toBe(false)
})

test('keeps the theme, the zoom and the window size over a restart', async (context) => {
  const desktop = await desktopFor(context)
  writeJson(join(desktop.userData, 'config.json'), { zoomFactor: '125' })
  // Without the driver's fixed size the window takes the stored one.
  const sized = { GPUI_KIT_DRIVER_SIZE: '' }
  let app = await App.launch(desktop, sized)
  await app.connect()
  // The theme's select lists System, Light and Dark.
  await app.select('theme-select', 2)
  await until('the theme', () => readJson(desktop.userData, 'config.json').theme === 'dark')
  const opened = windowSize(desktop)
  await app.resize(1320, 1024)
  await until('the new size', () => windowSize(desktop) === '1320x1024')
  expect(opened).not.toBe('1320x1024')
  expect(await app.quit()).toBe(0)

  app = await App.launch(desktop, sized)
  await app.shown('primary-pane')
  await until('the stored size', () => windowSize(desktop) === '1320x1024')
  expect((await app.shown('theme-select')).value).toBe('Dark')
  expect(readJson(desktop.userData, 'config.json').zoomFactor).toBe('125')
  expect(await app.quit()).toBe(0)
})
