// SPDX-License-Identifier: GPL-2.0-or-later
//
// The end-to-end tests of the GPUI app (e2e-gpui/README.md). Each file runs
// in a worker of its own, each test on a desktop of its own.

import { join } from 'node:path'
import { defineConfig } from 'vitest/config'

export default defineConfig({
  root: join(import.meta.dirname, '..'),
  test: {
    include: ['e2e-gpui/tests/**/*.e2e.ts'],
    testTimeout: 120_000,
    hookTimeout: 60_000,
    maxWorkers: 4,
  },
})
