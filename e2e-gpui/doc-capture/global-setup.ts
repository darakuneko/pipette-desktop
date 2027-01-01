// SPDX-License-Identifier: GPL-2.0-or-later
//
// Refuses a screenshot directory the capture may not write (paths.ts) before
// any app starts.

import { programPath } from '../helpers/app'
import { outputDirectory } from './camera'

export default function setup(): void {
  programPath()
  console.log(`Screenshots: ${outputDirectory()}`)
}
