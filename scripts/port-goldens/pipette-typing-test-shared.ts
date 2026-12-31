// SPDX-License-Identifier: GPL-2.0-or-later
// Copies the cases the TypeScript engine's tests write, and that both
// implementations answer alike, into the crate's fixtures. Part of
// pipette-typing-test.ts; alone:
//
//   npx tsx scripts/port-goldens/pipette-typing-test-shared.ts [source-root]
//
// `source-root` is the checkout the cases are read from, this one by default.

import { copyFileSync, existsSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const SHARED = ['romaji-single-n.json']

const from = resolve(process.argv[2] ?? ROOT, 'src/renderer/typing-test/__tests__/fixtures')
for (const name of SHARED) {
  const source = `${from}/${name}`
  if (!existsSync(source)) {
    process.stdout.write(`kept ${name}: there is no ${source}\n`)
    continue
  }
  copyFileSync(source, `${ROOT}/src-tauri/crates/pipette-typing-test/tests/fixtures/${name}`)
  process.stdout.write(`copied ${name}\n`)
}
