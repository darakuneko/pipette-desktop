// SPDX-License-Identifier: GPL-2.0-or-later
// Records what the TypeScript Typing Test does into the fixtures of
// src-tauri/crates/pipette-typing-test, and generates its romaji tables.
//
//   npx tsx scripts/port-goldens/pipette-typing-test.ts
//
// It copies the shared cases (pipette-typing-test-shared.ts) and makes two
// recordings, both run by vitest (pipette-typing-test-vitest.ts):
// - calls.json.gz: what the modules are called with and answer while their
//   existing tests run;
// - runs.json.gz: whole runs driven through the real hooks, with the state
//   after every event (pipette-typing-test-runs.ts).

import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { gzipSync } from 'node:zlib'
import type { Call, Instance } from './pipette-typing-test-record'
import './pipette-typing-test-data'
import './pipette-typing-test-shared'

const HERE = dirname(fileURLToPath(import.meta.url))
const ROOT = resolve(HERE, '../..')
const FIXTURES = `${ROOT}/src-tauri/crates/pipette-typing-test/tests/fixtures`
/** The local time zone both recordings run in. */
const TZ = 'America/New_York'

/** Calls kept per function, spread over all that were seen. */
const CALLS_PER_FUNCTION = 100
const INSTANCES_PER_CLASS = 120

function spread<T>(items: T[], max: number): T[] {
  if (items.length <= max) return items
  return Array.from({ length: max }, (_, i) => items[Math.floor((i * items.length) / max)])
}

function vitest(env: Record<string, string>): void {
  execFileSync('npx', ['vitest', 'run', '--config', `${HERE}/pipette-typing-test-vitest.ts`], {
    cwd: ROOT,
    stdio: 'inherit',
    env: { ...process.env, TZ, ...env },
  })
}

function recordCalls(dir: string): void {
  vitest({ PTT_RECORD_DIR: dir })
  const calls = new Map<string, Map<string, Call>>()
  const instances = new Map<string, Map<string, Instance>>()
  for (const file of readdirSync(dir).sort()) {
    const data = JSON.parse(readFileSync(join(dir, file), 'utf8')) as {
      calls: Record<string, Call[]>
      instances: Record<string, Instance[]>
    }
    for (const [name, list] of Object.entries(data.calls)) {
      const seen = calls.get(name) ?? new Map<string, Call>()
      calls.set(name, seen)
      for (const c of list) seen.set(JSON.stringify([c.args, c.random, c.protocol]), c)
    }
    for (const [name, list] of Object.entries(data.instances)) {
      const seen = instances.get(name) ?? new Map<string, Instance>()
      instances.set(name, seen)
      for (const i of list) seen.set(JSON.stringify(i), i)
    }
  }
  const pick = <T>(map: Map<string, Map<string, T>>, max: number): Record<string, T[]> =>
    Object.fromEntries([...map.keys()].sort().map((name) => [name, spread([...map.get(name)!.values()], max)]))
  const data = { tz: TZ, calls: pick(calls, CALLS_PER_FUNCTION), instances: pick(instances, INSTANCES_PER_CLASS) }
  writeFileSync(`${FIXTURES}/calls.json.gz`, gzipSync(JSON.stringify(data), { level: 9 }))
}

mkdirSync(FIXTURES, { recursive: true })
const dir = mkdtempSync(join(tmpdir(), 'ptt-record-'))
try {
  recordCalls(dir)
} finally {
  rmSync(dir, { recursive: true, force: true })
}
vitest({ PTT_RUNS_OUT: `${FIXTURES}/runs.json.gz`, PTT_TZ: TZ })
