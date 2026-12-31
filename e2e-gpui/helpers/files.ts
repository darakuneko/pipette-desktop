// SPDX-License-Identifier: GPL-2.0-or-later
//
// Reading and writing what the app keeps in its data folder.

import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'

export function readJson<T = Record<string, unknown>>(...path: string[]): T {
  return JSON.parse(readFileSync(join(...path), 'utf8')) as T
}

export function writeJson(path: string, value: unknown): void {
  mkdirSync(dirname(path), { recursive: true })
  writeFileSync(path, JSON.stringify(value, null, 2))
}

/** The folders of the stored keyboards, by uid. */
export function keyboards(userData: string): string[] {
  const dir = join(userData, 'sync', 'keyboards')
  return existsSync(dir) ? readdirSync(dir) : []
}

/** Every file below `dir` whose name ends with `suffix`. */
export function filesUnder(dir: string, suffix: string): string[] {
  if (!existsSync(dir)) return []
  return readdirSync(dir, { recursive: true, encoding: 'utf8' })
    .filter((name) => name.endsWith(suffix))
    .map((name) => join(dir, name))
}
