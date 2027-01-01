// SPDX-License-Identifier: GPL-2.0-or-later
// Builds dist/Pipette-win-x64.exe, the Windows installer, from the release
// build: pipette (crates/pipette-ui), pipette-mcp beside it, the icon and the
// licences (LICENSE and the list of the third-party software,
// dist/THIRD-PARTY-LICENSES.txt).
//
//   pnpm exec tsx scripts/package-windows/cli.ts [--release <dir>] [--out <file>]
//
// --release: where `cargo build --release` put the programs, by default
// target/release. Needs makensis of NSIS (installer.ts says which).

import { execFileSync, spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, statSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { parseArgs } from 'node:util'

import { REPO_ROOT } from '../script-vitest-config'
import { checkMakensisVersion, findMakensis, makensisArgs, OUTPUT, unknownConstants } from './installer'

function main(): void {
  const { values } = parseArgs({ options: { release: { type: 'string' }, out: { type: 'string' } } })
  const releaseDir = values.release ?? join(REPO_ROOT, 'target', 'release')
  const out = resolve(values.out ?? join(REPO_ROOT, OUTPUT))
  const { version } = JSON.parse(readFileSync(join(REPO_ROOT, 'package.json'), 'utf8')) as { version: string }
  const args = makensisArgs({
    root: REPO_ROOT,
    releaseDir,
    out,
    version,
    sizeOf: (path) => statSync(path).size,
  })

  const makensis = findMakensis(process.env, existsSync, process.platform)
  checkMakensisVersion(execFileSync(makensis, ['-VERSION'], { encoding: 'utf8' }))
  mkdirSync(dirname(out), { recursive: true })
  const run = spawnSync(makensis, args, { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 })
  if (run.error) throw run.error
  const log = `${run.stdout}${run.stderr}`
  process.stdout.write(log)
  if (run.status !== 0) throw new Error(`makensis ended with ${run.status ?? run.signal}`)
  const unknown = unknownConstants(log)
  if (unknown.length > 0) throw new Error(`the script uses what nothing defines:\n${unknown.join('\n')}`)
  console.log(`[package-windows] ${out}: ${statSync(out).size} bytes`)
}

try {
  main()
} catch (err) {
  console.error(`::error::package-windows: ${(err as Error).message}`)
  process.exit(1)
}
