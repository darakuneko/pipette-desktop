// SPDX-License-Identifier: GPL-2.0-or-later
// Vitest setup of the recording pass: seeded random numbers, and one record
// file per test file.

import { afterAll, expect } from 'vitest'
import { flush, installRandom } from './pipette-typing-test-record'

installRandom(20260101)

afterAll(() => {
  const dir = process.env.PTT_RECORD_DIR
  if (dir) flush(dir, (expect.getState().testPath ?? 'unknown').replace(/^.*\/src\//, 'src/'))
})
