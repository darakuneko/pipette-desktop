// SPDX-License-Identifier: GPL-2.0-or-later
//
// The screenshot captures of the operation guide from the GPUI app
// (`pnpm doc:screenshots`, Linux, with the builds of ../README.md).
// They go to docs/screenshots, or to PIPETTE_DOC_SCREENSHOT_DIR when that
// names a directory inside the temporary directory (paths.ts). Each file has
// a desktop and an app of its own, and each screenshot name is written by one
// file only, so the files run side by side.

import { join } from 'node:path'
import { defineConfig } from 'vitest/config'

export default defineConfig({
  root: join(import.meta.dirname, '..', '..'),
  test: {
    include: ['e2e-gpui/doc-capture/*.capture.ts'],
    globalSetup: ['e2e-gpui/doc-capture/global-setup.ts'],
    // The dates in the pictures are written in UTC on every machine.
    env: { TZ: 'UTC' },
    testTimeout: 15 * 60_000,
    hookTimeout: 60_000,
    maxWorkers: 4,
  },
})
