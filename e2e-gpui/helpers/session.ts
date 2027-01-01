// SPDX-License-Identifier: GPL-2.0-or-later
//
// A test's desktop, and what a failure leaves to read: a picture of each
// running app and its logs, under e2e-gpui/results/<test name>.

import { cpSync, mkdirSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { onTestFinished, type TestContext } from 'vitest'
import { running } from './app'
import { openDesktop, type Desktop } from './desktop'

const RESULTS = join(import.meta.dirname, '..', 'results')
const LOG_LINES = 80

export async function desktopFor(context: TestContext, screen?: string): Promise<Desktop> {
  const desktop = await openDesktop(screen)
  onTestFinished(async () => {
    try {
      if (context.task.result?.state === 'fail') await keep(desktop, context.task.name)
    } finally {
      for (const app of [...running]) app.kill()
      await desktop.close()
    }
  })
  return desktop
}

async function keep(desktop: Desktop, name: string): Promise<void> {
  const out = join(RESULTS, name.replace(/[^\w.-]+/g, '_'))
  mkdirSync(out, { recursive: true })
  await desktop.screenshot(join(out, `screen-${desktop.env.DISPLAY.slice(1)}.png`)).catch((err: unknown) => console.error(String(err)))
  for (const file of readdirSync(desktop.root)) {
    if (!file.endsWith('.log')) continue
    cpSync(join(desktop.root, file), join(out, file))
  }
  for (const app of running) console.error(app.log().split('\n').slice(-LOG_LINES).join('\n'))
  console.error(`what is left of "${name}": ${out}`)
}
