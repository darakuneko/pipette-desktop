#!/usr/bin/env node
// SPDX-License-Identifier: GPL-2.0-or-later
//
// Builds the MCP sidecar (src-tauri/crates/pipette-mcp) for the host and
// puts it where the externalBin of
// src-tauri/crates/pipette-ui/tauri.conf.json looks for it:
// src-tauri/crates/pipette-ui/binaries/pipette-mcp-<host triple>[.exe].
// `tauri bundle` fails when that file is missing, so this runs before the
// app is packed.
//
// Usage: node scripts/build-sidecar.mjs
// Plain JavaScript and Node's standard library only.

import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const srcTauri = join(dirname(fileURLToPath(import.meta.url)), '..', 'src-tauri')
const args = process.argv.slice(2)
if (args.length > 0) throw new Error(`unknown option: ${args.join(' ')}`)

function cargo(cargoArgs, options = {}) {
  return execFileSync('cargo', cargoArgs, { cwd: srcTauri, ...options })
}

const info = execFileSync('rustc', ['-vV'], { cwd: srcTauri, encoding: 'utf8' })
const hostLine = info.split('\n').find((line) => line.startsWith('host: '))
if (hostLine === undefined) throw new Error('rustc -vV printed no host triple')
const triple = hostLine.slice('host: '.length).trim()
const ext = triple.includes('windows') ? '.exe' : ''
const out = join(srcTauri, 'crates', 'pipette-ui', 'binaries', `pipette-mcp-${triple}${ext}`)
mkdirSync(dirname(out), { recursive: true })

const cargoArgs = ['build', '-p', 'pipette-mcp', '--release']
console.log(`[build-sidecar] cargo ${cargoArgs.join(' ')}`)
cargo(cargoArgs, { stdio: 'inherit' })
// The target directory cargo used: CARGO_TARGET_DIR or the configured one.
const metadata = JSON.parse(cargo(['metadata', '--format-version', '1', '--no-deps'], { encoding: 'utf8' }))
copyFileSync(join(metadata.target_directory, 'release', `pipette-mcp${ext}`), out)
console.log(`[build-sidecar] ${out}`)
