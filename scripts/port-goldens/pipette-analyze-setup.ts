// SPDX-License-Identifier: GPL-2.0-or-later
// Writes the calls a test file recorded.

import { afterAll } from 'vitest'
import { flush } from './pipette-analyze-recorder'

afterAll(flush)
