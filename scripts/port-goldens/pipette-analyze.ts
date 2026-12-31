// SPDX-License-Identifier: GPL-2.0-or-later
// Records the goldens of the pipette-analyze crate from the TypeScript
// modules: every call the renderer's Analyze tests and the scenarios make.
// Run from the repository root:
//   npx tsx scripts/port-goldens/pipette-analyze.ts

import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const OUT = join(ROOT, 'src-tauri/crates/pipette-analyze/tests/fixtures')
/** The calls, and their size, kept of one function of a module over every test
 * file. What the scenarios record by hand is all kept. */
const MAX_PER_FUNCTION = 120
const MAX_BYTES_PER_FUNCTION = 200_000
const RECORDED_BY_HAND = ['view', 'view-data', 'view-csv', 'ticks', 'dialogs', 'state', 'axes', 'axes-data', 'page', 'edges']

interface Entry {
  module: string
  fn: string
  [key: string]: unknown
}

const work = mkdtempSync(join(tmpdir(), 'pipette-analyze-goldens-'))
const run = spawnSync('npx', ['vitest', 'run', '-c', 'scripts/port-goldens/pipette-analyze-vitest.config.ts'], {
  cwd: ROOT,
  stdio: 'inherit',
  // toLocaleString without a locale follows the environment's.
  env: { ...process.env, LANG: 'en_US.UTF-8', LC_ALL: 'en_US.UTF-8', PIPETTE_GOLDEN_DIR: work },
})
if (run.status !== 0) {
  rmSync(work, { recursive: true, force: true })
  process.exit(run.status ?? 1)
}

const entries = new Map<string, Entry>()
for (const file of readdirSync(work)) {
  for (const entry of JSON.parse(readFileSync(join(work, file), 'utf-8')) as Entry[]) {
    entries.set(JSON.stringify(entry), entry)
  }
}
rmSync(work, { recursive: true, force: true })

const modules = new Map<string, Entry[]>()
const counts = new Map<string, number>()
const sizes = new Map<string, number>()
for (const key of [...entries.keys()].sort()) {
  const entry = entries.get(key) as Entry
  const name = `${entry.module}.${entry.fn}`
  const count = counts.get(name) ?? 0
  const size = sizes.get(name) ?? 0
  const full = count >= MAX_PER_FUNCTION || size + key.length > MAX_BYTES_PER_FUNCTION
  if (count > 0 && full && !RECORDED_BY_HAND.includes(entry.module)) continue
  counts.set(name, count + 1)
  sizes.set(name, size + key.length)
  const list = modules.get(entry.module) ?? []
  list.push(entry)
  modules.set(entry.module, list)
}

rmSync(OUT, { recursive: true, force: true })
mkdirSync(OUT, { recursive: true })
for (const [module, list] of modules) {
  const lines = list.map((e) => JSON.stringify(e))
  writeFileSync(join(OUT, `${module}.json`), `[\n${lines.join(',\n')}\n]\n`)
}
console.log([...counts].sort().map(([name, count]) => `${name} ${count}`).join('\n'))
