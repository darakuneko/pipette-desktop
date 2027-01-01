// SPDX-License-Identifier: GPL-2.0-or-later
//
// The screenshots: the app's window as the test's X server shows it (the
// UI driver cannot render a picture on Linux), saved whole or cut to an
// element's bounds. The directory is checked by paths.ts, and a picture of
// one single colour (a frame that was never painted) is an error.

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import type { App, Element } from '../helpers/app'
import { windowOf } from '../helpers/x11'
import { screenshotDir, screenshotPath } from './paths'
import { cropImage, decodePng, encodePng, isSolidColour, type RgbaImage } from './png'

/** The size of every full-window screenshot, at scale 1. */
export const WINDOW = { width: 1440, height: 1024 }

/** Where the pointer rests for a picture: on nothing that answers it. */
export const PARKED: [number, number] = [2, 2]

const SETTLE_MS = 250
const SETTLE_TIMEOUT_MS = 5_000

let directory: string | null = null

/** The directory this run writes to, made on first use. */
export function outputDirectory(): string {
  if (directory === null) {
    directory = screenshotDir()
    mkdirSync(directory, { recursive: true })
  }
  return directory
}

/** The window as the X server shows it now. */
export async function picture(app: App): Promise<RgbaImage> {
  const path = join(app.desktop.root, `shot-${app.pid}.png`)
  await app.desktop.screenshot(path, await windowOf(app.desktop, app.pid))
  return decodePng(readFileSync(path))
}

/** The window once two pictures in a row are the same, so that what was
 *  loading or animating is done; the last picture when something keeps
 *  moving. */
export async function settled(app: App): Promise<RgbaImage> {
  const deadline = Date.now() + SETTLE_TIMEOUT_MS
  let last = await picture(app)
  for (;;) {
    await new Promise((done) => setTimeout(done, SETTLE_MS))
    const next = await picture(app)
    if (next.data.equals(last.data) || Date.now() > deadline) return next
    last = next
  }
}

function save(name: string, image: RgbaImage): void {
  if (isSolidColour(image)) throw new Error(`${name}.png is one single colour`)
  writeFileSync(screenshotPath(outputDirectory(), `${name}.png`), encodePng(image))
  console.log(`  ${name}.png`)
}

export interface WindowOptions {
  /** Leaves the pointer where it is, for a picture of a hover or a drag. */
  keepPointer?: boolean
  /** The size the window is expected to have. */
  size?: { width: number; height: number }
}

/** Saves `name.png`, the whole window. */
export async function shootWindow(app: App, name: string, options: WindowOptions = {}): Promise<void> {
  if (!options.keepPointer) await app.pointer('move', ...PARKED)
  const image = await settled(app)
  const size = options.size ?? WINDOW
  // A picture of another size than the app's window, in logical pixels,
  // would mean a scale other than 1.
  const [logical] = await app.windows()
  if (logical.width !== image.width || logical.height !== image.height) {
    throw new Error(`${name}.png: the window is drawn at a scale other than 1`)
  }
  if (image.width !== size.width || image.height !== size.height) {
    throw new Error(`${name}.png: the window is ${image.width}x${image.height}, not ${size.width}x${size.height}`)
  }
  save(name, image)
}

/** Saves `name.png`, the part of the window inside the element's bounds. */
export async function shootElement(
  app: App,
  name: string,
  target: string | Element,
  options: Pick<WindowOptions, 'keepPointer'> & {
    /** Takes the picture at once, before a tooltip shows. */
    at?: 'once'
  } = {},
): Promise<void> {
  if (!options.keepPointer) await app.pointer('move', ...PARKED)
  if (typeof target === 'string') await app.shown(target)
  const image = options.at === 'once' ? await picture(app) : await settled(app)
  // Read after the settle: a panel may still have been growing.
  const element = typeof target === 'string' ? await app.shown(target) : target
  save(name, cropImage(image, element.bounds))
}
