// SPDX-License-Identifier: GPL-2.0-or-later
//
// The moves the captures share beyond the app's own (../helpers/app.ts).

import type { App, Element } from '../helpers/app'
import { until } from '../helpers/until'

export const pause = (ms: number): Promise<void> => new Promise((done) => setTimeout(done, ms))

/** Longer than the app's tooltip delay. */
const TOOLTIP_MS = 700

/** Opens the select `id` and clicks its option labelled `label`. */
export async function choose(app: App, id: string, label: string): Promise<void> {
  await app.click(id)
  const option = await until(`the option ${label} of ${id}`, async () =>
    (await app.findAll('role:listboxoption')).find(
      (e) => e.label === label && (e.path?.at(-1) ?? '').startsWith(`${id}-option-`),
    ),
  )
  await app.click(option.path!.at(-1)!)
  await app.gone(option.path!.at(-1)!)
}

/** The centre of an element. */
export function centre({ bounds }: Element): [number, number] {
  return [bounds.x + bounds.width / 2, bounds.y + bounds.height / 2]
}

/** Saves the window with the pointer resting on the element, its tooltip
 *  shown. */
export async function hovered(app: App, id: string): Promise<void> {
  await app.pointer('move', ...centre(await app.shown(id)))
  await pause(TOOLTIP_MS)
}

/** Takes the selection off the keymap and off the picker's tiles, by a click
 *  on an empty part of the picker: a tile clicked while a key is selected is
 *  assigned to it. */
export async function deselect(app: App): Promise<void> {
  await app.clickAt(900, 800)
}

/** Opens a popover on the keymap's top left key by a double click, on its
 *  upper part: on a masked key that is the outer keycode, and the lower part
 *  the inner one. */
export async function openKeyPopover(app: App): Promise<void> {
  const [x, y] = await app.topKeyAt(0)
  await app.clickAt(x, y - 13, 2)
  await app.shown('popover-search-input')
}
