// SPDX-License-Identifier: GPL-2.0-or-later
//
// A key drag to swap in progress: `key-drag-swap.png`. On the virtual
// keyboard, presses the left button on one key, moves onto the key next to
// it and, still holding, captures the keyboard pane with the dashed outline
// of the dragged key and the highlight of the key under the pointer. Then
// Escape cancels the drag before the release, so nothing is written, and
// the spec checks both keys still show their keycodes.
//
//   pnpm doc:screenshots --spec e2e-tauri/doc-capture/specs/key-drag-swap.ts

import { captureNamed, connectToEditor, outputDirectory, prepareCapture } from '../common'
import { Page } from '../page'

const PANE = '[data-testid="editor-content"] [data-testid="primary-pane"]'
/** Two letter keys side by side on the home row, so both marks show. */
const SOURCE_POS = '2,1'
const TARGET_POS = '2,2'
/** Past the 4 px that turns a press into a drag (`use-key-drag-swap.ts`). */
const START_MOVE_PX = 10

function keyAt(page: Page, pos: string) {
  return page.locator(`${PANE} g[data-key-pos="${pos}"]`)
}

async function centreOf(page: Page, pos: string): Promise<{ x: number; y: number }> {
  const box = await keyAt(page, pos).boundingBox()
  if (!box) throw new Error(`the key ${pos} has no size`)
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 }
}

async function legends(page: Page): Promise<[string | null, string | null]> {
  return [await keyAt(page, SOURCE_POS).textContent(), await keyAt(page, TARGET_POS).textContent()]
}

describe('key drag swap screenshot', () => {
  it('captures a key being dragged onto the next key', async () => {
    const page = new Page()
    await prepareCapture(page)
    await connectToEditor(page)

    const before = await legends(page)
    const from = await centreOf(page, SOURCE_POS)
    const to = await centreOf(page, TARGET_POS)

    await page.mouse.move(from.x, from.y)
    await page.mouse.down()
    let cancelled = false
    try {
      // A first short move starts the drag on the source key, the second
      // brings the pointer over the target.
      await page.mouse.move(from.x + START_MOVE_PX, from.y)
      await page.mouse.move(to.x, to.y)
      await page.locator('[data-testid="key-drag-source"]').waitFor({ state: 'visible', timeout: 5000 })
      await page.locator('[data-testid="key-drag-target"]').waitFor({ state: 'visible', timeout: 5000 })
      await captureNamed(page, 'key-drag-swap', { element: page.locator(PANE) })
      await page.keyboard.press('Escape')
      await page.locator('[data-testid="key-drag-source"]').waitFor({ state: 'detached', timeout: 5000 })
      cancelled = true
    } finally {
      // On a failure above, cancel the drag and move off every key before
      // the release, so the release never drops onto a key and swaps.
      if (!cancelled) {
        await page.keyboard.press('Escape')
        await page.mouse.move(2, 2)
      }
      await page.mouse.up()
    }
    // Park the pointer in the empty top-left corner, off every key.
    await page.mouse.move(2, 2)
    await page.waitForTimeout(500)

    const after = await legends(page)
    if (before[0] !== after[0] || before[1] !== after[1]) {
      throw new Error(`the cancelled drag changed the keys: ${JSON.stringify(before)} -> ${JSON.stringify(after)}`)
    }

    console.log(`\nScreenshots saved to: ${outputDirectory()}`)
  })
})
