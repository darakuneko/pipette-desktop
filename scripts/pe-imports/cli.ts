// SPDX-License-Identifier: GPL-2.0-or-later
// Usage and purpose: imports.ts.

import { readFileSync } from 'node:fs'

import { importedDlls, refused } from './imports'

const paths = process.argv.slice(2)
if (paths.length === 0) {
  console.error('usage: npx tsx scripts/pe-imports/cli.ts <program>...')
  process.exitCode = 2
}
for (const path of paths) {
  const { imports, delayed } = importedDlls(readFileSync(path))
  console.log(`${path}\n  imports: ${imports.join(', ')}\n  delayed: ${delayed.join(', ') || '(none)'}`)
  const bad = [...imports, ...delayed].filter(refused)
  if (bad.length > 0) {
    console.error(`::error::${path} needs what a PC may not have: ${bad.join(', ')}`)
    process.exitCode = 1
  }
}
